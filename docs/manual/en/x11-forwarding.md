---
title: "X11 forwarding"
description: "Show a server's graphical programs on this computer: turn forwarding on, get an X server ready, read the status bar, and fix a window that never appears."
sidebar:
  order: 105
---

X11 forwarding lets a graphical program running on the server draw its window on your own screen. Run `xclock`, `wireshark` or `gedit` in the terminal and the window appears on this computer, while the program keeps computing on the server. Forwarding belongs to the terminal tab: each host terminal that asked for it has one of its own, and closing the tab stops it.

Forwarding is for SSH hosts only. [Local terminals](terminal.md#local-terminal-tab-names), Telnet and serial ports forward no X11.

## Enabling forwarding

1. Get an X server ready on this computer first. An X11 desktop on Linux has one; a Wayland session needs XWayland, which most distributions start by default. macOS needs [XQuartz](https://www.xquartz.org), Windows needs an X server such as VcXsrv or MobaXterm — install it and start it.
2. Open the [host dialog's “Advanced”](hosts.md#advanced) and turn on “Enable X11 forwarding”.
3. Connect to the host again. Forwarding is asked for while the SSH session is set up, so the change takes effect on the next connection.

The server's sshd has to allow forwarding too (`X11Forwarding yes` in `sshd_config`) and have `xauth` installed. When the server refuses, the terminal says “The server refused X11 forwarding. Turn on X11Forwarding in its sshd_config”, and the connection itself carries on as usual.

## Which display windows appear on

The `DISPLAY` sshd gives the remote shell, `localhost:10.0` and the like, names the server's side. ShellRS carries it to this computer's `DISPLAY`, by the same rules the X toolkits use:

| This computer's `DISPLAY` | Carried to |
| --- | --- |
| `:n`, `unix:n`, `localhost:n` | this computer's unix socket `/tmp/.X11-unix/Xn` |
| an absolute path | the socket at that path (how XQuartz names its launchd socket) |
| any other `host:n` | the TCP port 6000+n on `host` first, and this computer's unix socket if that answers nothing |

When `host` is this computer's own name, the first way answers nothing and the fallback takes it. The screen number after the display number (the `.0` of `localhost:10.0`) has nothing to do with forwarding: one socket serves every screen, and the program is what picks a screen.

The authorisation cookie is read from this computer's `.Xauthority`, picked by display number, and written into the program's setup packet, so only your own X server answers. The `xauth` command does not need to be installed.

## The status bar

Once forwarding is up, the right of the status bar shows `X11 :1`, where `:1` is this computer's display number; while programs are being carried, the number of connections follows, as in `X11 :1 · 2`. Pointing at it shows the whole sentence.

A program holds its connection for as long as it runs, so the count is also how many windows this computer owes you: when a window takes its time, this says the forwarding works and the program did come over, and that the trouble is with the window itself.

## Known limitations

- **A forwarded window can end up behind ShellRS.** Those windows are not ShellRS's: they are top-level windows of this computer's X server, placed by the window manager. To keep a new window from stealing focus, a window manager puts it below the current one, which is easy to miss with ShellRS maximised. Switch to it with Alt+Tab, the taskbar or the Dock — ShellRS cannot change their stacking order.
- **At most 16 programs are carried at once.** A connection past that waits on the server's side until one of them ends.
- **One forwarding per terminal tab**, counted on its own. Two terminals on the same host forward independently of each other.

## Troubleshooting

| What happens | Why, and what to do |
| --- | --- |
| The terminal says “This computer has no X display to show on” | This computer's `DISPLAY` is unset, or set to something unrecognised: no X server is running (XQuartz on macOS, VcXsrv on Windows), or ShellRS was started from an environment with no `DISPLAY`. Start the X server and connect again |
| The terminal says “Couldn’t reach this computer's X server” | Nothing answers where `DISPLAY` points: the X server is not running, or not on that socket or port. Check that it is running and that `DISPLAY` matches it |
| The terminal says “The server refused X11 forwarding” | The server allows none: `X11Forwarding` is `no` in its `sshd_config`, or it has no `xauth`. Change it, restart sshd, and connect again |
| The status bar shows no `X11` item | This host has no “Enable X11 forwarding”, or the tab in front is not one of its terminals |
| The status bar shows `X11` and a count above 0, but no window | The window is most likely behind ShellRS: switch to it with Alt+Tab or the taskbar. The program may also have drawn and exited — look for its own error in the terminal |
| The count stays at 0 and the program says `cannot open display` | The program did not inherit the shell's `DISPLAY` on the server: one started by `sudo -u`, `su` or a systemd service does not get it, and has to `export DISPLAY` itself |

Forwarding never touches the connection itself: with no X server to go to, the graphical program fails and the terminal carries on.
