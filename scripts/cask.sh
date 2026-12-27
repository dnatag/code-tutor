#!/usr/bin/env bash
# Prints the Homebrew cask for a release: scripts/cask.sh 0.1.0 folder-with-the-downloads > Casks/know-why.rb
# URL replaces the address of the release, to try a cask before there is one.
set -euo pipefail

version=$1
folder=$2
url=${URL:-"https://github.com/dnatag/know-why/releases/download/v#{version}"}
sum() { shasum -a 256 "$folder/$1" | cut -d' ' -f1; }

# On lines of their own, because a missing file has to stop the script.
mac_arm=$(sum know-why-macos-arm64.dmg)
mac_intel=$(sum know-why-macos-x64.dmg)
linux_arm=$(sum know-why-linux-arm64.AppImage)
linux_intel=$(sum know-why-linux-x64.AppImage)

cat <<EOF
cask "know-why" do
  arch arm: "arm64", intel: "x64"

  version "$version"
  sha256 arm:          "$mac_arm",
         intel:        "$mac_intel",
         arm64_linux:  "$linux_arm",
         x86_64_linux: "$linux_intel"

  on_macos do
    url "$url/know-why-macos-#{arch}.dmg"

    depends_on macos: :ventura

    app "Know-Why.app"

    caveats <<~TEXT
      Apple hasn't checked this app, so macOS blocks it after installing
      and after each update. Try to open it, then allow it in
      System Settings > Privacy & Security with "Open Anyway".
    TEXT
  end
  on_linux do
    url "$url/know-why-linux-#{arch}.AppImage"

    app_image "know-why-linux-#{arch}.AppImage", target: "Know-Why.AppImage"
  end

  name "Know-Why"
  desc "Short courses on the code your agents wrote"
  homepage "https://github.com/dnatag/know-why"

  # Not the lessons in ~/.code-tutor and ~/.code-tutor-app: they can't be downloaded again.
  zap trash: [
    "~/.local/share/io.github.dnatag.know-why",
    "~/Library/Caches/io.github.dnatag.know-why",
    "~/Library/WebKit/io.github.dnatag.know-why",
  ]
end
EOF
