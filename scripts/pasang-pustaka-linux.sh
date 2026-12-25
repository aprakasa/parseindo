#!/usr/bin/env bash
# Memasang yang dibutuhkan GPUI untuk dibangun di Debian dan Ubuntu.
set -euo pipefail

sudo apt-get update
sudo apt-get install --yes --no-install-recommends \
    clang cmake gcc g++ pkg-config \
    libfontconfig-dev libssl-dev libvulkan1 libwayland-dev \
    libx11-xcb-dev libxkbcommon-x11-dev libzstd-dev
