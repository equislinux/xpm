use super::*;

fn metadata(name: &str, kernel: &str) -> String {
    format!(
        "schema = 1\nname = \"{name}\"\nversion = \"1.2.3\"\nrelease = 4\n\
         description = \"Test module\"\nlicense = \"GPL-2.0-only\"\nkernel = \"{kernel}\"\n\
         abi_major = 1\nabi_minor = 2\n"
    )
}

fn install_kernel(root: &Path, kernel: &str, abi: &str) {
    let directory = kernel_root(root).join(kernel);
    fs::create_dir_all(&directory).expect("kernel dir");
    fs::write(directory.join("module-abi"), abi).expect("module-abi");
    fs::write(directory.join("version"), kernel).expect("version");
}

fn install_module(root: &Path, kernel: &str, name: &str, text: &str) {
    let directory = modules_root(root).join(kernel);
    fs::create_dir_all(&directory).expect("module dir");
    fs::write(directory.join(format!("{name}.toml")), text).expect("metadata");
    fs::write(directory.join(format!("{name}.kmod")), b"ELF").expect("kmod");
}

#[test]
fn parses_schema_one_metadata_and_optional_fields() {
    let text = format!(
        "{}depends = [\"kavrion-module-other>=1\"]\nparams = [\"debug=0\"]\n",
        metadata("virtio-net", "7.3.8-kavrion")
    );
    let parsed = ModuleMetadata::parse(&text).expect("metadata");
    assert_eq!(parsed.schema, 1);
    assert_eq!(parsed.name, "virtio-net");
    assert_eq!(parsed.release, 4);
    assert_eq!(parsed.depends.len(), 1);
    assert_eq!(parsed.params, vec!["debug=0"]);
}

#[test]
fn metadata_roundtrips_through_toml_and_atomic_write() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let parsed = ModuleMetadata::parse(&metadata("virtio-net", "7.3.8-kavrion")).expect("metadata");
    let path = tmp.path().join("virtio-net.toml");
    parsed.write(&path).expect("write");
    let written = ModuleMetadata::load(&path).expect("reload");
    assert_eq!(written, parsed);
    assert!(fs::read_to_string(&path)
        .expect("text")
        .contains("name = \"virtio-net\""));
}

#[test]
fn accepts_numeric_and_string_release() {
    let numeric = metadata("virtio-net", "7.3.8-kavrion");
    assert_eq!(
        ModuleMetadata::parse(&numeric)
            .expect("numeric release")
            .release,
        4
    );
    let string = numeric.replace("release = 4", "release = \"4\"");
    assert_eq!(
        ModuleMetadata::parse(&string)
            .expect("string release")
            .release,
        4
    );
    let invalid = numeric.replace("release = 4", "release = \"x\"");
    assert!(ModuleMetadata::parse(&invalid).is_err());
}

#[test]
fn missing_schema_defaults_to_one() {
    let text = metadata("virtio-net", "7.3.8-kavrion")
        .lines()
        .filter(|line| !line.starts_with("schema"))
        .collect::<Vec<_>>()
        .join("\n");
    let parsed = ModuleMetadata::parse(&text).expect("metadata");
    assert_eq!(parsed.schema, MODULE_SCHEMA_VERSION);
}

#[test]
fn rejects_missing_required_field_and_future_schema() {
    let missing =
        metadata("virtio-net", "7.3.8-kavrion").replace("license = \"GPL-2.0-only\"\n", "");
    let error = ModuleMetadata::parse(&missing).expect_err("missing license");
    assert!(error.to_string().contains("license"), "{error}");

    let future = metadata("virtio-net", "7.3.8-kavrion").replace("schema = 1", "schema = 2");
    let error = ModuleMetadata::parse(&future).expect_err("schema 2");
    assert!(
        error.to_string().contains("unsupported metadata schema 2"),
        "{error}"
    );
}

#[test]
fn validates_installed_modules_and_abi() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    install_kernel(root, "7.3.8-kavrion", "KMA 1.3\n");
    install_module(
        root,
        "7.3.8-kavrion",
        "virtio-net",
        &metadata("virtio-net", "7.3.8-kavrion"),
    );

    let check = check(root).expect("check");
    assert!(check.is_ok(), "{:?}", check.issues);
    assert_eq!(check.modules.len(), 1);
    assert_eq!(
        check.modules[0].metadata.as_ref().expect("metadata").name,
        "virtio-net"
    );
}

#[test]
fn reports_name_kernel_and_abi_mismatches() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    install_kernel(root, "7.3.8-kavrion", "KMA 2\n");
    let text = metadata("other-name", "9.9.9-kavrion");
    install_module(root, "7.3.8-kavrion", "virtio-net", &text);

    let check = check(root).expect("check");
    assert!(!check.is_ok());
    let messages = check
        .issues
        .iter()
        .map(|issue| issue.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(messages.contains("does not match file stem"), "{messages}");
    assert!(messages.contains("does not match directory"), "{messages}");
    assert!(
        messages.contains("incompatible with kernel ABI 2"),
        "{messages}"
    );
}

#[test]
fn flags_orphan_kmod_without_metadata() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    install_kernel(root, "7.3.8-kavrion", "KMA 1");
    let directory = modules_root(root).join("7.3.8-kavrion");
    fs::create_dir_all(&directory).expect("dir");
    fs::write(directory.join("orphan.kmod"), b"ELF").expect("kmod");

    let check = check(root).expect("check");
    assert_eq!(check.modules.len(), 1);
    assert!(check
        .issues
        .iter()
        .any(|issue| issue.message.contains("missing metadata")));
    let error = write_index(root).expect_err("index must fail");
    assert!(error.to_string().contains("orphan"), "{error}");
}

#[test]
fn index_is_sorted_stable_and_idempotent() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    install_kernel(root, "7.3.8-kavrion", "KMA 1");
    install_kernel(root, "6.12.0-kavrion", "KMA 1");
    install_module(
        root,
        "7.3.8-kavrion",
        "zeta",
        &metadata("zeta", "7.3.8-kavrion"),
    );
    install_module(
        root,
        "7.3.8-kavrion",
        "alpha",
        &metadata("alpha", "7.3.8-kavrion"),
    );
    install_module(
        root,
        "6.12.0-kavrion",
        "beta",
        &metadata("beta", "6.12.0-kavrion"),
    );

    let first = write_index(root).expect("first index");
    assert!(first.changed);
    assert_eq!(first.entries, 3);
    let content = fs::read_to_string(index_path(root)).expect("index");
    let lines = content.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 3);
    assert_eq!(
        lines[0],
        "beta\t1.2.3\t6.12.0-kavrion\t6.12.0-kavrion/beta.kmod"
    );
    assert_eq!(
        lines[1],
        "alpha\t1.2.3\t7.3.8-kavrion\t7.3.8-kavrion/alpha.kmod"
    );
    assert_eq!(
        lines[2],
        "zeta\t1.2.3\t7.3.8-kavrion\t7.3.8-kavrion/zeta.kmod"
    );

    let second = write_index(root).expect("second index");
    assert!(!second.changed);
    assert_eq!(
        fs::read_to_string(index_path(root)).expect("index"),
        content
    );
}

#[test]
fn index_does_not_require_the_kernel_tree() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    let directory = modules_root(root).join("7.3.8-kavrion");
    fs::create_dir_all(&directory).expect("dir");
    fs::write(
        directory.join("virtio-net.toml"),
        metadata("virtio-net", "7.3.8-kavrion"),
    )
    .expect("metadata");
    fs::write(directory.join("virtio-net.kmod"), b"ELF").expect("kmod");

    let check = check(root).expect("check");
    assert!(!check.is_ok(), "check still validates the kernel tree");
    let outcome = write_index(root).expect("index generation only needs metadata");
    assert_eq!(outcome.entries, 1);
    assert!(fs::read_to_string(outcome.path)
        .expect("index")
        .contains("virtio-net\t1.2.3\t7.3.8-kavrion"));
}

#[test]
fn empty_module_tree_writes_an_empty_index() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let root = tmp.path();
    let outcome = write_index(root).expect("index");
    assert_eq!(outcome.entries, 0);
    assert!(outcome.changed);
    assert_eq!(fs::read_to_string(outcome.path).expect("index"), "");
}

#[test]
fn atomic_write_replaces_content_and_keeps_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::TempDir::new().expect("tmp");
    let path = tmp.path().join("profile");
    fs::write(&path, "kavrion\n").expect("seed");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("mode");

    write_atomic(&path, b"arch-compat\n").expect("atomic write");
    assert_eq!(fs::read_to_string(&path).expect("content"), "arch-compat\n");
    assert_eq!(
        fs::metadata(&path).expect("metadata").permissions().mode() & 0o777,
        0o640
    );
    let leftovers = fs::read_dir(tmp.path())
        .expect("dir")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn parses_module_abi_variants() {
    assert_eq!(parse_module_abi("KMA 1\n"), Some((1, None)));
    assert_eq!(parse_module_abi("KMA 1.4"), Some((1, Some(4))));
    assert_eq!(parse_module_abi("2"), Some((2, None)));
    assert_eq!(parse_module_abi("2.0\n"), Some((2, Some(0))));
    assert_eq!(parse_module_abi("KMA nope"), None);
    assert_eq!(parse_module_abi(""), None);
}
