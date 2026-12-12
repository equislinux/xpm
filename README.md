<h1 align="center">X Package Manager</h1>
<p align="center">
    <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg">
    <img alt="Rust" src="https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white">
    <img alt="Version" src="https://img.shields.io/badge/version-0.1.1-blue">
    <img alt="Tests" src="https://img.shields.io/badge/tests-local%20suite-2ea44f">
</p>


<p align="center">Native package manager for the X distribution, written in Rust.</p>

<h2 align="center" id="documentation">Documentation</h2>

<p>Start with the <a href="docs/README.md">documentation index</a>.</p>

<ul>
    <li><strong>Core</strong>
        <ul>
            <li><a href="docs/en/cli.md">CLI reference</a> / <a href="docs/es/cli.md">Referencia CLI</a> — commands, flags, environment variables and exit codes</li>
            <li><a href="docs/en/usage.md">Usage (English)</a> / <a href="docs/es/usage.md">Uso (Español)</a></li>
            <li><a href="docs/en/architecture.md">Architecture (English)</a> / <a href="docs/es/architecture.md">Arquitectura (Español)</a></li>
            <li><a href="docs/en/overview-and-status.md">Overview and status</a> / <a href="docs/es/overview-and-status.md">Resumen y estado</a></li>
            <li><a href="docs/en/module-map.md">Module map</a> / <a href="docs/es/module-map.md">Mapa de módulos</a></li>
            <li><a href="docs/en/kavrion-integration.md">Kavrion integration</a> / <a href="docs/es/kavrion-integration.md">Integración con Kavrion</a> — <code>xpm kavrion</code>, modules and versioned <code>linux</code> diagnostics</li>
        </ul>
    </li>
    <li><strong>Operations</strong>
        <ul>
            <li><a href="docs/en/install-and-upgrade.md">Install and upgrade</a> / <a href="docs/es/install-and-upgrade.md">ES</a></li>
            <li><a href="docs/en/signing.md">Signed repositories and keyring</a> / <a href="docs/es/signing.md">ES</a></li>
            <li><a href="docs/en/fetch-targets.md">Fetch targets and mirrors</a> / <a href="docs/es/fetch-targets.md">ES</a></li>
            <li><a href="docs/en/generations.md">Generations and snapshots</a> / <a href="docs/es/generations.md">ES</a></li>
            <li><a href="docs/en/resolver.md">Dependency resolver</a> / <a href="docs/es/resolver.md">ES</a></li>
            <li><a href="docs/en/integration.md">Integration with xpkg and x-repo</a> / <a href="docs/es/integration.md">ES</a></li>
            <li><a href="docs/en/independence.md">Independence from pacman</a> / <a href="docs/es/independence.md">ES</a></li>
            <li><a href="docs/en/xfetch-full-flow.md">End-to-end fetch example</a> / <a href="docs/es/xfetch-full-flow.md">ES</a></li>
        </ul>
    </li>
    <li><strong>Project</strong>
        <ul>
            <li><a href="CONTRIBUTING.md">Contributing</a></li>
            <li><a href="SECURITY.md">Security policy</a></li>
            <li><a href="SUPPORT.md">Support</a></li>
            <li><a href="CODE_OF_CONDUCT.md">Code of conduct</a></li>
            <li><a href="ROADMAP.md">Roadmap</a></li>
            <li><a href="https://github.com/equislinux/wiki">Wiki</a></li>
        </ul>
    </li>
</ul>

<h2 align="center" id="overview">Overview</h2>

<p><code>xpm</code> manages Arch-style <code>.pkg.tar.zst</code> packages and
ALPM repository databases, and the native <code>.xp</code> format produced by
<a href="https://github.com/equislinux/xpkg"><code>xpkg</code></a>. It resolves
dependencies with <code>resolvo</code>, verifies detached OpenPGP signatures
through the system <code>gpg</code> keyring, and keeps its own local package
database.</p>

<h2 align="center" id="what-it-does">What it does</h2>

<table>
    <thead>
        <tr>
            <th>Area</th>
            <th>Function</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td>Packages</td>
            <td><code>sync</code>, <code>install</code>, <code>upgrade</code>, <code>remove</code>, <code>build</code>, <code>bootstrap</code>; local <code>.xp</code> and Arch packages; SAT dependency resolution.</td>
        </tr>
        <tr>
            <td>Repositories</td>
            <td>Arch <code>.db</code>/<code>.files</code> databases, multiple mirrors, conditional sync (ETag/304) and the native GitHub-hosted <code>.xp</code> endpoint.</td>
        </tr>
        <tr>
            <td>Verification</td>
            <td>Detached OpenPGP signatures for packages and databases, per-repository <code>sig_level</code>, and a verification cache for unchanged artifacts.</td>
        </tr>
        <tr>
            <td>Compatibility</td>
            <td>Pacman-style aliases, <code>query</code>/<code>check</code>/<code>file-db</code> commands, and <code>check --repair</code> for corrupted local manifests.</td>
        </tr>
        <tr>
            <td>Performance</td>
            <td>Parallel downloads, signature checks, metadata parsing and extraction; cache reuse; opt-in parallel extraction of safe upgrades.</td>
        </tr>
    </tbody>
</table>

<h2 align="center" id="quick-install">Quick install</h2>

<p>Install the latest published build:</p>

<pre><code class="language-bash">curl -fsSL https://raw.githubusercontent.com/equislinux/xpm/main/install.sh | bash
</code></pre>

<p><code>INSTALL_PREFIX</code> and <code>XPM_PKG_URL</code> override the install
prefix and package URL; see <a href="install.sh"><code>install.sh</code></a>.</p>

<p>Build from source:</p>

<pre><code class="language-bash">git clone https://github.com/equislinux/xpm.git
cd xpm
cargo build --release
sudo install -Dm755 target/release/xpm /usr/local/bin/xpm
</code></pre>

<h2 align="center" id="quick-start">Quick start</h2>

<pre><code class="language-bash">sudo xpm sync                 # refresh repository metadata
sudo xpm install &lt;package&gt;    # install a package and its dependencies
sudo xpm upgrade              # upgrade the system
sudo xpm check --repair       # rebuild a corrupted local files manifest
</code></pre>

<p><code>xpm check --repair</code> rebuilds the <code>files</code> manifest from
the stored <code>.MTREE</code> without touching installed files. Use
<code>xpm --help</code> for all commands and <code>xpm &lt;command&gt; --help</code>
for flags.</p>

<h2 align="center" id="configuration">Configuration</h2>

<p>Configuration lives in <code>/etc/xpm.conf</code> (TOML). The full example is
<a href="etc/xpm.conf.example"><code>etc/xpm.conf.example</code></a>; command and
configuration details are in the <a href="docs/en/cli.md">CLI reference</a> and
<a href="docs/en/usage.md">usage guide</a>.</p>

<h2 align="center" id="security">Security</h2>

<p>Packages and databases support detached OpenPGP signatures through the system
<code>gpg</code> keyring. <code>sig_level</code> and <code>database_sig_level</code>
control <code>required</code>/<code>optional</code>/<code>never</code>
enforcement. Keyring setup and troubleshooting:
<a href="docs/en/signing.md"><code>docs/en/signing.md</code></a>.</p>

<h2 align="center" id="status">Status</h2>

<p>Current version: <code>0.1.1</code>. Development roadmap:
<a href="ROADMAP.md">ROADMAP.md</a>.</p>

<h2 align="center" id="license">License and contributors</h2>

<p>GPL-3.0-or-later. See <a href="LICENSE">LICENSE</a>. Contributors are
acknowledged in <a href="ACKNOWLEDGMENTS.md">ACKNOWLEDGMENTS.md</a>.</p>
