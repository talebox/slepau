# The node, as one image — the only dockerfile left.
#
# One binary carrying auth, chunk, kurji, vreji and tavla, with the web dist
# baked in (`build node`, feature `embed-web`), so the image is a base
# plus one file.
#
# Ports are the ones nginx already proxies to, and they come from the one
# routing table — config/routes.toml is the source of truth (`route_ports`
# in scripts/nginx.nu, first_boot's generated defaults); this EXPOSE list
# and comment are a copy for a reader (docs/dedup_2026-08-30.md 3.6):
#   4000  the embedded web dist (TALEBOX_WEB_SOCKET)
#   4001  auth   4002 chunk   4003 kurji   4004 vreji   4008 tavla
#
# Everything per-service in the environment carries the service's prefix
# ({SERVICE}_{NAME}, then {NAME}); config/talebox/prod.toml is the list.
from archlinux

run pacman-key --init
run pacman -Sy --noconfirm archlinux-keyring
run pacman -Syu --noconfirm

# ffmpeg is kurji's converter floor; the optional ones (poppler,
# rsvg-convert, heif-convert, dcraw_emu, magick) unlock more source kinds
# and are picked up from PATH at boot, so adding them here is enough.
run pacman -Sy --noconfirm --needed openssl ffmpeg
run pacman -S --noconfirm --needed tzdata

workdir /server
cmd ["./talebox"]
expose 4000 4001 4002 4003 4004 4008

copy ./talebox ./
