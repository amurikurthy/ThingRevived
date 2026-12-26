# Working on a real Car Thing over USB

For whoever sits at the computer that the Car Thing is plugged into, a person or a Claude Code session.
Needs version 0.2.1 or later on the Car Thing. In 0.2.0 the login refuses its own password.

The Car Thing becomes a small network card. It is `10.42.1.2`, and the computer gets an address beside it.
It gives the computer no route to anywhere else, so the internet connection stays as it was.

| Computer | What it needs |
|---|---|
| macOS | Nothing. Press **Allow** if it asks about a new accessory |
| Linux | Nothing. If no address appears, turn on DHCP for the new network card |
| Windows 11 | Nothing. The card shows as "UsbNcm Host Device" |
| Windows 10 | It has no driver for this kind of card. Use another computer |

Use the cable and the port that worked for flashing: some cables only carry power.

## 1. Open the login, once

On the Car Thing, go to the end of Settings, hold **ThingRevived** for two seconds, and turn on **Login over
USB**. (In 0.2 it is **SSH over USB**, in plain sight.) A password appears under it. It is only for the next
step, and the person types it themselves, in their own terminal, never in a chat.

Make a key for this work, unless there is one:

```
ssh-keygen -t ed25519 -N "" -f ~/.ssh/thingrevived
```

The person then leaves that key on the Car Thing, and types the password when it asks:

```
cat ~/.ssh/thingrevived.pub | ssh -o StrictHostKeyChecking=accept-new root@10.42.1.2 "cat >> /var/lib/thingrevived/ssh/authorized_keys"
```

On Windows, in Command Prompt (not PowerShell). Here the key goes inside the command, because Windows' `ssh`
loses what is piped into it when the first try at the password is wrong:

```
for /f "usebackq delims=" %k in ("%USERPROFILE%\.ssh\thingrevived.pub") do ssh -o StrictHostKeyChecking=accept-new root@10.42.1.2 "echo '%k' >> /var/lib/thingrevived/ssh/authorized_keys; cat /var/lib/thingrevived/ssh/authorized_keys"
```

It has to end by printing one line that starts with `ssh-ed25519`. If it prints nothing, the key is not there.

From then on this works with no password, also after the Car Thing restarts:

```
ssh -i ~/.ssh/thingrevived root@10.42.1.2 uptime
```

Turning the switch off on the Car Thing closes the login and forgets the keys.

## 2. Measure

The app can go through every screen by itself, with a finger that isn't there, and write down how each was
drawn. It does that at each of the four sizes, which takes about six minutes, and works best with music on
and the phone connected. `touch` in place of `echo all >` does only the size that is set:

```
echo all > /run/thingrevived/tour; journalctl -u thingrevived -f | grep --line-buffered tour:
```

Each line is one move: pictures drawn and shown a second, how many refreshes of the panel should have had a
new picture and got none (`late`), the longest wait for one, and what the processor, new covers and the
graphics chip took, in milliseconds that only 1 drawing in 20 went over. The aim is 60 shown, about 120
drawn, and none late. The last line adds the late ones up.

To see that the microphones work, `touch /run/thingrevived/mic` listens for three seconds and writes down how loud
it was, ten times a second, as `mic:` lines. It keeps no sound.

To watch it while a person uses it, it can write such numbers down once a second, until the next restart:

```
mkdir -p /run/systemd/system/thingrevived.service.d
printf '[Service]\nEnvironment=THINGREVIVED_LOG_FRAMES=1\n' > /run/systemd/system/thingrevived.service.d/log.conf
systemctl daemon-reload && systemctl restart thingrevived
journalctl -u thingrevived -f | grep frames:
```

Seconds in which nothing moved are left out. Worth having beside it:

```
cat /sys/class/devfreq/*/cur_freq /sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq
cat /sys/class/thermal/thermal_zone*/temp
cat /sys/kernel/debug/dri/*/state
dmesg | grep -iE "panfrost|meson|dsi" | tail
```

## 3. Try a test build without flashing

GitHub builds the app for the Car Thing at every push to `main`. Get the newest one, and put it where it
survives a restart:

```
gh run download --repo amurikurthy/ThingRevived --name car-thing-app --dir /tmp/tr
ssh -i ~/.ssh/thingrevived root@10.42.1.2 "mkdir -p /var/lib/thingrevived/dev"
scp -i ~/.ssh/thingrevived /tmp/tr/thingrevived root@10.42.1.2:/var/lib/thingrevived/dev/
```

A build made for 0.3 also runs on 0.2.1, apart from updates. Then, on the Car Thing, run that one in place of the built-in one:

```
chmod 755 /var/lib/thingrevived/dev/thingrevived
mkdir -p /run/systemd/system/thingrevived.service.d
printf '[Service]\nExecStart=\nExecStart=/var/lib/thingrevived/dev/thingrevived\n' > /run/systemd/system/thingrevived.service.d/dev.conf
systemctl daemon-reload && systemctl restart thingrevived
```

A restart of the Car Thing always goes back to the built-in one, because `/run` is empty then. So a build
that doesn't start costs nothing: unplug it and plug it in again.

## Leave alone

Don't write to `/dev/mmcblk*` or `/mnt/uboot-env`, and don't run `factory-reset`. Those are what makes it
start. The system itself is read-only on purpose, and nothing here needs it to be otherwise.
