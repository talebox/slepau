# A fixture -> nivid_barop

I close terminals the way other people close doors. So the box got a unit file, same as the printer and the thing that dims the lights at night:

```ini
# ~/.config/systemd/user/talebox.service
[Unit]
Description=talebox — the house's box

[Service]
ExecStart=%h/bin/talebox
# stable: it updates itself. A new signed binary shows up, it restarts
# into it; if the new one crash-loops, it rolls back on its own. Nobody
# is woken up.
Environment=TALEBOX_UPDATE=stable

[Install]
WantedBy=default.target
```

```sh
systemctl --user enable --now talebox
```

That was the last time I thought about whether it was running 🕯️. Which left the question of what was actually [behind the address](chunk/govok_mofan).
