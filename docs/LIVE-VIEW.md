# Live view: a smooth setup

Live view shows Grimoire's page in a computer's browser as you write
([how to turn it on](../wiki/english/Using-Grimoire.md#live-view)). When everything between the two is quick, the
pen's line follows your hand closely and evenly. This page is for making it so and keeping it so: what to set up
first, how to see how late the line is, and how to find the slow part.

Where a figure was measured, the page says on what. What we have not measured is listed at the end.

## The short list

1. **Put the Kindle or the tablet on 5 GHz Wi-Fi** ([how](#the-home-network)). If the line stutters, this comes first.
2. **Use Firefox, or a Chromium browser** (Chrome, Edge, Brave, Arc). Safari works, but is slower at this.
3. **Connect the computer to the router with a network cable**, or put it on 5 GHz too.
4. **Keep the Live view tab open**, and close Live view tabs nobody looks at.
5. **Turn on Latency for a minute** and see [what the figures mean](#read-the-latency-figures).

With an Android tablet, a [USB cable](#an-android-tablet) avoids the pauses of Wi-Fi altogether. If you use picture
in picture (a small window that floats over your other work), [one browser setting](#the-computer) makes it sharper.

## The home network

The pen is read hundreds of times a second and each reading is sent at once, so the line needs a link that never
pauses. A fast internet connection makes no difference: nothing of Live view leaves your home.

**Why 5 GHz.** A router sends Wi-Fi on two bands, like two radio stations: 2.4 GHz reaches farther, 5 GHz is
quicker. The same Kindle Scribe, timed with small test messages to a Mac and back at different hours of one day:

| | 5 GHz | 2.4 GHz at its worst |
|---|---|---|
| 90% of answers within | 7 ms | over 200 ms |
| Pauses | none over 12 ms | about 250 ms in every 330 ms |

On 2.4 GHz the line stopped and caught up three times a second. It came and went, so a good minute on 2.4 GHz
proves little. That was one Kindle and one router; yours may do better.

**Get it onto 5 GHz and keep it there.** Many routers give both bands one name. A device then picks the band by
itself, shows you no choice, and may move to 2.4 GHz later.

1. Open the router's app, or type the address printed on the router into a browser, and sign in.
2. In its Wi-Fi settings, give 5 GHz a name of its own. The switch that joins the bands is often called Smart
   Connect or band steering: turn it off. Or turn 2.4 GHz off, if nothing at home needs it. Many smart plugs,
   printers and older devices do.
3. In the Kindle's or the tablet's own Wi-Fi settings, join the 5 GHz name, and forget the old one.

The router's app usually lists the devices connected to it with their band, so you can check there.

**Also:**

- 5 GHz does not reach as far. Write in the router's room if you can.
- If several Wi-Fi boxes cover your home (a mesh or a repeater), they often talk to each other over Wi-Fi too. Stay
  near the one the internet cable goes to.
- Both devices must be on the same router. Its 2.4 GHz name, its 5 GHz name and its network cable normally count as
  one network; a guest network often does not.
- If the address does not open at all, turn off a VPN on the computer, and on a Mac allow the browser in **System
  Settings > Privacy & Security > Local Network**.

## The computer

- **Its own link.** If both devices are on Wi-Fi, each reading crosses the air twice: to the router, then to the
  computer. A network (Ethernet) cable from the computer to the router takes one of the two away. A laptop without
  the socket needs a small USB adapter.
- **The browser.** From version 27, Safari runs pages from a plain `http` address on your network without its fast
  JavaScript engine, on purpose, and Live view is such a page. Scaling a whole tablet page took 1.7 s that way
  against 0.03 s with the fast engine (timed outside the browser, Apple M5 Pro), and the pen's line waits meanwhile
  ([#641](https://github.com/grimoire-notes/grimoire-scribe/issues/641)).
- **Safari's limit of 60 pictures a second.** Safari draws a page only about 60 times a second, whatever the display can
  do ([#632](https://github.com/grimoire-notes/grimoire-scribe/issues/632)), until you switch that limit off. A page
  cannot do it for you. On a Mac: Safari's **Settings**, **Advanced**, turn on **Show features for web developers**.
  Then, under **Feature Flags**, turn off **Prefer Page Rendering Updates near 60fps**, quit Safari and open it again.
  With the limit off, Safari 27 on a 240 Hz display drew a page 240 times a second. On a 60 Hz display it changes
  nothing.
- **Safari one screen behind.** You open a menu on the device and Safari still shows the one before. Safari can keep the
  end of an update back until more arrives, so the new screen comes with the next change, or after 15 seconds at most.
  Hold the pen near the screen and move it a little: that is enough of a change. Timed on a Kindle Scribe, 4 of 10
  updates waited, the longest 15 s ([#645](https://github.com/grimoire-notes/grimoire-scribe/issues/645)).
- **The display.** The line moves once for each picture the display shows: every 17 ms at 60 Hz, 8 ms at 120 Hz,
  4 ms at 240 Hz. A faster display takes a few milliseconds off, in Safari too once
  its limit is switched off (above).
- **A busy computer** alone does not slow the drawing much. On a Mac with more work waiting than it has processors for
  (a load of 24), Safari with its limit off still drew a plain page 240 times a second, 4 ms apart and 6 ms at worst.
  That is the drawing only: what a busy computer does to the readings on their way is not measured.
- **Picture in picture.** The page's address is plain `http`, so browsers hold back their best floating window until
  you allow that address. **View settings**, in the bar beside the page, shows the steps for your browser. Keep the
  original tab open while the picture floats. If the device's address changes, allow the new one, or have the router
  always give the device the same address. In Safari it can need two presses, and is half the display's height at most
  ([#640](https://github.com/grimoire-notes/grimoire-scribe/issues/640)).
- **A big screen, an audience.** Press **M** for Monitor mode: the page fits the window and the controls fade. Two can
  watch at once, a computer watching through Napture among them. A third browser only shows "Reconnecting...", so for
  more people share your computer's screen instead.
- **A phone or an iPad** can watch too, but nearly every browser there is Safari inside.

## The device

**A Bluetooth keyboard or controller** shares the air with 2.4 GHz Wi-Fi, one more reason for 5 GHz. If the line
stutters, try a minute with it switched off.

### A Kindle

Live view on a Kindle goes over Wi-Fi. Over the USB cable is being built
([#644](https://github.com/grimoire-notes/grimoire-scribe/issues/644)). Changing the Kindle's Wi-Fi power saving is no
cure: it ended the stutter once in each direction, and the stutter came back.

### An Android tablet

**A short pause every few minutes is Android's.** While the screen is on, Android 11 looks for other access points of
your network, soon after waking and then every 160 seconds, and nothing leaves the tablet meanwhile. On a Supernote
Manta no reading came for about 93 ms at each of the three times we caught while writing, and once for another 0.3 s
a second later. Android's low latency mode for apps did not stop it. While the link is good, Android looks only on
the channels where it saw your network's name in the last hour, so a name that is on 5 GHz alone may shorten the
pause; we have not measured by how much.

**A USB cable** avoids it. Over the cable three such searches passed while writing, and no reading was late. It takes
a cable that carries data, not only power, and a typed command:

1. On the tablet, allow USB debugging. On a Supernote it comes with the switch that allows installing apps from
   outside its store (sideloading).
2. On the computer, download Google's
   [platform tools](https://developer.android.com/tools/releases/platform-tools), unzip them, and open a terminal in
   that folder.
3. Connect the cable, and turn Live view on. Leave the tablet on Wi-Fi: without it the card shows no code.
4. Type `./adb forward tcp:8765 tcp:8765` (on Windows without the `./`). The first time, the tablet asks whether to
   allow this computer: say yes, and type it again.
5. Open `http://localhost:8765/live` in the browser and type the code from the tablet.

Do step 4 again whenever the cable was out. If the computer says the port is in use, type
`./adb forward tcp:9000 tcp:8765` and open `http://localhost:9000/live`. Browsers trust `localhost`, so picture in
picture needs no permission there, and Safari keeps its fast engine.

## Read the Latency figures

In the browser, open **View settings** in the bar beside the page and turn on **Latency**. It shows how late things
are, in milliseconds (ms, thousandths of a second), as three figures over the last 1000 measurements: **p50** (half
are quicker), **p90** (nine in ten are quicker) and **max** (the slowest of them).

- **Pen age at paint**: from the pen's reading to the line being drawn in the browser. This is the one you feel. It
  covers the last two to four seconds of writing.
- **Page image age at paint**: the same for the finished picture that replaces the quick line. You see it only as the
  line settling into its final look. One slow picture stays in its max for a minute or more.
- **Playout delay**: how long the page holds the line back on purpose, so that readings that come unevenly still make
  an even line. It grows when the link pauses, up to 160 ms.
- **Clock uncertainty**: how far off the two ages may be. It is larger while the pen is away, so read it while you
  write.

**What is good?** For the pen, a p90 under 30 ms, close to the p50. A healthy Supernote Manta in Safari showed
17.5 / 24.5 / 38.5 ms, and a healthy Kindle Scribe a p90 of 13 to 25 ms. The time your display takes to light up comes
on top.

| You see | It means | Do |
|---|---|---|
| p90 under 30, max under 50 | All is well | Nothing |
| max jumps to 70 or more, and the line stopped too | The link paused for a moment | Android tablet: [above](#an-android-tablet). Else check the band |
| max jumps every 30 seconds, and you saw nothing | The readout is measuring its clock again | Nothing |
| p90 and max in the hundreds, Playout delay high | The link pauses all the time | 5 GHz, nearer to the router |
| Everything high in one browser only | That browser | Try Firefox or a Chromium browser |
| High for the first two seconds of writing, then fine | A known limit ([#630](https://github.com/grimoire-notes/grimoire-scribe/issues/630)) | Nothing |
| max of many seconds, once | Most likely the pen was away and came back | Nothing |

## Find the slow part

1. **Another browser** on the same computer. Better there: it was the browser.
2. **Another place**, beside the router. Better there: it was the Wi-Fi.
3. **Another computer.** Better there: it was the computer or its link.
4. If none of these helps, [open an issue](https://github.com/grimoire-notes/grimoire-scribe/issues) with the Latency
   figures, the device, the browser, and which of these steps you tried.

**Not measured yet:** how much a network cable from the computer to the router gains, Bluetooth, what a busy
computer does to the readings on their way, a VPN, a crowded Wi-Fi channel, recording, Wi-Fi 6E and 7 routers, and any computer other than a Mac. If you find out,
please say so in an issue.

*For contributors: a change or a finding that makes Live view smoother or less so updates this page in the same pull
request.*
