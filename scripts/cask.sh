#!/usr/bin/env bash
# Prints the Homebrew cask for a release: scripts/cask.sh 0.1.0 folder-with-the-downloads > Casks/code-tutor.rb
# URL replaces the address of the release, to try a cask before there is one.
set -euo pipefail

version=$1
folder=$2
url=${URL:-"https://github.com/dnatag/code-tutor/releases/download/v#{version}"}
sum() { shasum -a 256 "$folder/$1" | cut -d' ' -f1; }

# On lines of their own, because a missing file has to stop the script.
mac_arm=$(sum code-tutor-macos-arm64.dmg)
mac_intel=$(sum code-tutor-macos-x64.dmg)
linux_arm=$(sum code-tutor-linux-arm64.AppImage)
linux_intel=$(sum code-tutor-linux-x64.AppImage)

cat <<EOF
cask "code-tutor" do
  arch arm: "arm64", intel: "x64"

  version "$version"
  sha256 arm:          "$mac_arm",
         intel:        "$mac_intel",
         arm64_linux:  "$linux_arm",
         x86_64_linux: "$linux_intel"

  on_macos do
    url "$url/code-tutor-macos-#{arch}.dmg"

    depends_on macos: :ventura

    app "code-tutor.app"

    caveats <<~TEXT
      Apple hasn't checked this app, so macOS blocks it after installing
      and after each update. Try to open it, then allow it in
      System Settings > Privacy & Security with "Open Anyway".
    TEXT
  end
  on_linux do
    url "$url/code-tutor-linux-#{arch}.AppImage"

    app_image "code-tutor-linux-#{arch}.AppImage", target: "code-tutor.AppImage"
  end

  name "code-tutor"
  desc "Teaches you a codebase in short lessons, beside the code"
  homepage "https://github.com/dnatag/code-tutor"

  # Not the lessons in ~/.code-tutor and ~/.code-tutor-app: they can't be downloaded again.
  zap trash: [
    "~/.local/share/io.github.dnatag.code-tutor",
    "~/Library/Caches/io.github.dnatag.code-tutor",
    "~/Library/WebKit/io.github.dnatag.code-tutor",
  ]
end
EOF
