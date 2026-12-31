#!/bin/sh
# Usage: scripts/formula.sh <tag> <dir with the heartbii-<tag>-<target>.tar.gz archives>
# Packs a Homebrew bottle from each archive into the same dir, then prints the Homebrew formula to stdout.
set -eu
tag=$1 dir=$2
version=${tag#v}
url=https://github.com/trickylab/heartbii/releases/download/$tag
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

sha() {
  shasum -a 256 "$dir/$1" | cut -d' ' -f1
}

# Prints the formula, with $1 as its bottle block.
formula() {
  cat <<EOF
class Heartbii < Formula
  desc "Keeps your Mac awake while AI coding agents work"
  homepage "https://github.com/trickylab/heartbii"
  version "$version"
  license "MIT"
$1
  depends_on :macos

  on_macos do
    on_arm do
      url "$url/heartbii-$tag-aarch64-apple-darwin.tar.gz"
      sha256 "$arm"
    end
    on_intel do
      url "$url/heartbii-$tag-x86_64-apple-darwin.tar.gz"
      sha256 "$intel"
    end
  end

  # A formula, not a cask: the app is not notarized, and macOS blocks such an app when a cask installs it.
  def install
    prefix.install "heartbii.app"
    # Through opt, so that the path stays the same after an upgrade.
    bin.write_exec_script opt_prefix/"heartbii.app/Contents/MacOS/heartbii"
  end

  service do
    run opt_prefix/"heartbii.app/Contents/MacOS/heartbii"
    process_type :interactive
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/heartbii --version")
  end
end
EOF
}

# Packs what the formula installs and prints the checksum. Without a bottle, Homebrew treats the
# install as a build from source and refuses it when the Command Line Tools are old.
bottle() {
  keg=$work/$1/heartbii/$version
  mkdir -p "$keg/bin" "$keg/.brew"
  tar -xzf "$dir/heartbii-$tag-$2.tar.gz" -C "$keg"
  # Homebrew puts its own folder in place of @@HOMEBREW_PREFIX@@.
  cat > "$keg/bin/heartbii" <<'EOF'
#!/bin/bash
exec "@@HOMEBREW_PREFIX@@/opt/heartbii/heartbii.app/Contents/MacOS/heartbii" "$@"
EOF
  chmod 755 "$keg/bin/heartbii"
  formula "" > "$keg/.brew/heartbii.rb"
  tar -czf "$dir/heartbii-$version.$1.bottle.tar.gz" -C "$work/$1" heartbii
  sha "heartbii-$version.$1.bottle.tar.gz"
}

arm=$(sha "heartbii-$tag-aarch64-apple-darwin.tar.gz")
intel=$(sha "heartbii-$tag-x86_64-apple-darwin.tar.gz")
# macOS 11 is the minimum in scripts/bundle.sh. Homebrew uses these bottles on every later macOS too.
arm_bottle=$(bottle arm64_big_sur aarch64-apple-darwin)
intel_bottle=$(bottle big_sur x86_64-apple-darwin)
formula "
  bottle do
    root_url \"$url\"
    sha256 cellar: :any_skip_relocation, arm64_big_sur: \"$arm_bottle\"
    sha256 cellar: :any_skip_relocation, big_sur:       \"$intel_bottle\"
  end
"
