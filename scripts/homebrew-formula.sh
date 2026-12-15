#!/usr/bin/env bash
set -euo pipefail

tag=${1:?Usage: homebrew-formula.sh TAG ARCHIVE_DIR}
archives=${2:?Usage: homebrew-formula.sh TAG ARCHIVE_DIR}
if [[ ! $tag =~ ^v[0-9]{2}\.[0-9]{2}\.[0-9]{2}$ ]]; then
  printf 'Expected a vYY.MM.DD release tag, got %s\n' "$tag" >&2
  exit 1
fi

archive_sha() {
  local checksum
  checksum=$(shasum -a 256 "$archives/audiotop-$1.tar.gz") || return 1
  printf '%s' "${checksum%% *}"
}

mac_arm=$(archive_sha aarch64-apple-darwin)
mac_intel=$(archive_sha x86_64-apple-darwin)
linux_arm=$(archive_sha aarch64-unknown-linux-gnu)
linux_intel=$(archive_sha x86_64-unknown-linux-gnu)
base="https://github.com/aroum/audiotop/releases/download/$tag"

cat <<FORMULA
class Audiotop < Formula
  desc "Terminal audio analyzer and visualizer"
  homepage "https://github.com/aroum/audiotop"
  version "${tag#v}"
  license "MIT"

  if OS.mac?
    if Hardware::CPU.arm?
      url "$base/audiotop-aarch64-apple-darwin.tar.gz"
      sha256 "$mac_arm"
    elsif Hardware::CPU.intel?
      url "$base/audiotop-x86_64-apple-darwin.tar.gz"
      sha256 "$mac_intel"
    end
  elsif OS.linux?
    if Hardware::CPU.arm?
      url "$base/audiotop-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "$linux_arm"
    elsif Hardware::CPU.intel?
      url "$base/audiotop-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "$linux_intel"
    end
  end

  on_linux do
    depends_on "alsa-lib"
  end

  def install
    bin.install "audiotop"
  end

  test do
    assert_equal "audiotop $tag", shell_output("#{bin}/audiotop --version").strip
  end
end
FORMULA
