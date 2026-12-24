# Writes THIRD-PARTY-NOTICES.txt: the licences of all code built into kraal.exe.
# Run it with PowerShell 7 after changing or updating a library, or Rust itself:
#   pwsh tools/third-party-notices.ps1

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path $PSScriptRoot
$manifest = Join-Path $root 'Cargo.toml'
$target = 'x86_64-pc-windows-msvc'

# Each licence text once, with the names of everything that uses it.
$texts = [ordered]@{}
function Add-Notice([string]$Name, [string]$Text) {
    $Text = ($Text -replace "`r", '').Trim()
    if (-not $texts.Contains($Text)) { $texts[$Text] = [Collections.Generic.List[string]]::new() }
    if (-not $texts[$Text].Contains($Name)) { $texts[$Text].Add($Name) }
}

# 1. The libraries. Macros run during the build and are not in the exe.
$used = cargo tree --manifest-path $manifest --locked --target $target -e 'normal,no-proc-macro' --prefix none -f '{p}' |
    ForEach-Object { ($_ -split ' ')[0, 1] -join ' ' } | Sort-Object -Unique
$packages = (cargo metadata --manifest-path $manifest --locked --format-version 1 --filter-platform $target |
    ConvertFrom-Json).packages
foreach ($package in $packages | Sort-Object name, version) {
    $name = "$($package.name) $($package.version)"
    if ($package.name -eq 'kraal' -or $used -notcontains "$($package.name) v$($package.version)") { continue }
    # Every library offers MIT, some as one of several choices. Stop if that changes.
    if ($package.license -notmatch '\bMIT\b') { throw "$name has the licence '$($package.license)'. Check it by hand." }
    $files = Get-ChildItem (Split-Path $package.manifest_path) -File
    $file = $files | Where-Object Name -in 'LICENSE-MIT', 'LICENSE' | Sort-Object Name -Descending | Select-Object -First 1
    if (-not $file) { throw "$name has no MIT licence file. Check it by hand." }
    Add-Notice $name (Get-Content $file -Raw)
    # A licence that applies as well as MIT, not instead of it.
    if ($package.license -match 'AND Unicode-3.0') {
        Add-Notice $name (Get-Content ($files | Where-Object Name -eq 'LICENSE-UNICODE') -Raw)
    }
}

# 2. Rust's standard library, and the libraries inside it on Windows.
$rustDocs = Join-Path (rustc --print sysroot) 'share/doc/rust'
$mit = Get-Content (Join-Path $rustDocs 'licenses/MIT.txt') -Raw
Add-Notice 'Rust standard library' ($mit -replace '<year> <copyright holders>', 'The Rust Project Developers')
$unicode = Get-Content (Join-Path $rustDocs 'licenses/Unicode-3.0.txt') -Raw
Add-Notice 'Rust standard library (Unicode tables)' $unicode

$html = Get-Content (Join-Path $rustDocs 'COPYRIGHT-library.html') -Raw
# These are the .rlib files in the Windows toolchain that come from outside Rust.
# 'windows-link' is one too. Kraal uses it directly, so part 1 covers it.
$inside = 'cfg-if', 'hashbrown', 'rustc-demangle'
$found = @()
foreach ($section in ($html -split '<h3>') | Select-Object -Skip 1) {
    if ($section -notmatch '^\W*([\w-]+?)-(\d[^<]*)</h3>') { continue }
    $library, $version = $Matches[1], $Matches[2]
    if ($library -notin $inside) { continue }
    $found += $library
    $notices = [regex]::Matches($section, '(?s)<summary><code>(LICENSE[^<]*)</code></summary>\s*<pre>(.*?)</pre>')
    $chosen = $notices | Where-Object { $_.Groups[1].Value -match '^LICENSE(-MIT.*|\.md|\.txt|-ZLIB.*)?$' } |
        Sort-Object { $_.Groups[1].Value -notmatch 'MIT' } | Select-Object -First 1
    if (-not $chosen) { throw "No licence text found for $library $version in Rust's notices." }
    Add-Notice "$library $version (in the Rust standard library)" ([Net.WebUtility]::HtmlDecode($chosen.Groups[2].Value))
}
$missing = $inside | Where-Object { $_ -notin $found }
if ($missing) { throw "Not in Rust's notices: $($missing -join ', ')" }

# 3. Write the file.
$line = '=' * 78
$output = @(
    'Third-party notices for Kraal'
    ''
    'Kraal itself has the MIT licence in the LICENSE file. It contains the software'
    'below, under these licences. Where a choice of licences is offered, Kraal uses'
    'the one shown here.'
)
foreach ($text in $texts.Keys) {
    $output += '', $line, ($texts[$text] -join "`n"), $line, '', $text
}
$path = Join-Path $root 'THIRD-PARTY-NOTICES.txt'
[IO.File]::WriteAllText($path, ($output -join "`n") + "`n")
"Wrote $path with $($texts.Count) licence texts."
