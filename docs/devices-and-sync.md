# Several devices

Joining a phone or a computer, sync, what relays can see. [All guides](README.md)

Every device keeps all your data and works alone. When two of them meet, each one gives the other the lines it does not have yet. No change is ever lost by this. When you go back to a backup on one device, the others [go back too](data-and-backup.md#copy-and-restore).

```sh
life devices add
```

shows a code. It works once, for 10 minutes, and only while this window is open. On the phone, open **Laptop** in the menu and scan it. On another computer type `life devices join <code>`. From then on both have the data of both.

Whoever has the code while it works, even as a photo, can join. A joined device can read and write everything, also in the name of your other devices, so join only your own. The laptop says at once who joined and how to forget them. When the code no longer works, a photo of it still shows the network addresses and the public key of this laptop: enough to knock, not to get in.

A phone has one laptop. When it joins another one, it leaves the first.

| Command | What it does |
| --- | --- |
| `life devices` | The devices you share with, and when each was last in sync |
| `life devices forget <name>` | Takes the name the device joined with, also when it now calls itself otherwise. Ends the connection at once, also in the middle of a sync. The device gets and gives nothing more until it joins with a new code. What it already has stays on it |
| `life sync --once` | Meets every known device now |
| `life sync` | Stays, answers the others and passes on each change a few seconds after you make it |

To keep it running all the time:

```sh
mkdir -p ~/.config/systemd/user
life sync --service > ~/.config/systemd/user/life-sync.service
systemctl --user daemon-reload
systemctl --user enable --now life-sync.service
```

The phone syncs when you open the app, a moment after each change and about once an hour in the background, and only while `life sync` runs on the laptop. While the laptop is away, the phone shows how many changes wait. A long first sync goes in small parts and goes on where it was cut. If one of the two has an older Life, it keeps the lines it cannot read yet and says so; a Life so old that it cannot keep them is told as another version, and the changes go on waiting.

The phone can also [ask the assistant of the laptop](assistant.md#from-the-phone). That needs an open Life besides `life sync`: the one carries the words, the other answers them. Only devices you joined can ask, and a forgotten one cannot any more.

Both devices have to be on at the same time. They find each other on the home network or over the internet through [iroh](https://www.iroh.computer). The connection is encrypted from device to device, so the public relays that help when there is no direct way cannot read it. They do see the internet addresses of your devices, when they talk and how much. The name service sees the public key of each device and which relay it uses. Both belong to n0, the makers of iroh. The question for a key goes through the name server of your network, or a public one such as Cloudflare when that one fails, so these see the public key too. Life does not ask your router to open a port.

The key of this device and the list of the others are in `~/.local/state/life/sync`, readable only by you, and are never sent to the other devices. They belong to one data folder: with another `LIFE_DIR`, Life refuses to sync, so sample data cannot get into your real data.
