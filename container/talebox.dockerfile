# The node, as one image.
#
# The per-service dockerfiles (x86/armv7hf/slepau) are still what
# `organize_out` writes, one per binary — the dev and per-service
# deployment lane doesn't change. This is the M3 packaging: one binary
# carrying auth, chunk, media and vreji, with the web dist baked in
# (`build_node`, feature `embed-web`), so the image is a base plus one
# file.
#
# Ports are the ones nginx already proxies to, unchanged:
#   4000  the embedded web dist (TALEBOX_WEB_SOCKET)
#   4001  auth   4002 chunk   4003 media   4004 vreji
#
# Everything per-service in the environment carries the service's prefix
# ({SERVICE}_{NAME}, then {NAME}); config/talebox/prod.toml is the list.
from archlinux

run pacman-key --init
run pacman -Sy --noconfirm archlinux-keyring
run pacman -Syu --noconfirm

# ffmpeg is media's converter floor; the optional ones (poppler,
# rsvg-convert, heif-convert, dcraw_emu, magick) unlock more source kinds
# and are picked up from PATH at boot, so adding them here is enough.
run pacman -Sy --noconfirm --needed openssl ffmpeg
run pacman -S --noconfirm --needed tzdata

workdir /server
cmd ["./talebox"]
expose 4000 4001 4002 4003 4004

copy ./talebox ./
