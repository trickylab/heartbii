#!/bin/sh
# Usage: scripts/formula.sh <tag> <dir with heartbii-<tag>-<target>.tar.gz.sha256 files>
# Prints the Homebrew formula for the release to stdout.
set -eu
tag=$1 dir=$2
block() {
  sha=$(cut -d' ' -f1 "$dir/heartbii-$tag-$2.tar.gz.sha256")
  printf '    on_%s do\n      url "%s"\n      sha256 "%s"\n    end\n' "$1" \
    "https://github.com/trickylab/heartbii/releases/download/$tag/heartbii-$tag-$2.tar.gz" "$sha"
}
arm=$(block arm aarch64-apple-darwin)
intel=$(block intel x86_64-apple-darwin)
cat <<EOF
class Heartbii < Formula
  desc "Keeps your Mac awake while AI coding agents work"
  homepage "https://github.com/trickylab/heartbii"
  version "${tag#v}"
  license "MIT"

  depends_on :macos

  on_macos do
$arm
$intel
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
