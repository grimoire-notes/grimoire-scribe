# Live view: a smooth setup

Live view shows Grimoire's page in a computer's browser as you write
([how to turn it on](../wiki/english/Using-Grimoire.md#live-view)). The pen's line is a few milliseconds behind your hand
when everything between the two is quick. This page is for making it so and keeping it so: what to set up
first, how to see how late the line is, and how to find the slow part.

Each figure here was measured, and says on what. What we have not measured is listed at the end.

## The short list

In order of how much each one helps:

1. **Put the Kindle or the tablet on 5 GHz Wi-Fi.** This matters more than everything else together.
2. **Connect the computer to the router with a cable**, or put it on 5 GHz too.
3. **Use Firefox, or a Chromium browser** (Chrome, Edge, Brave, Arc). Safari works, but is slower at this.
4. **Let the browser treat the address as secure, once**, for the sharpest picture in picture.
5. **Keep the Live view tab open** while the picture floats, and close views nobody looks at.
6. **Turn on Latency for a minute** and compare with [the figures below](#read-the-latency-figures).

On an Android tablet, a [USB cable](#an-android-tablet) can take the place of Wi-Fi.

## The home network

Nearly all of the delay you can do something about is Wi-Fi. The pen is read hundreds of times a second and
each reading is sent at once, so the line needs a link that never pauses. A fast internet connection makes no
difference: nothing of Live view leaves your home.

**Why 5 GHz.** The same Kindle Scribe in the same room, timed with `ping` to a Mac and back:

| | 5 GHz | 2.4 GHz |
|---|---|---|
| 90% of answers within | 7 ms | over 200 ms |
| Pauses | none over 12 ms | about 250 ms in every 330 ms |

On 2.4 GHz the line stopped and caught up three times a second. That was one Kindle and one router, and yours
may do better, but if the line stutters, look at the band first.

**See which band it is on.** Your router's page or app lists the devices connected to it, most of them with
the band. On a jailbroken Kindle with SSH, `iw dev wlan0 link` prints the frequency: 5000 or more is 5 GHz.

**Get it onto 5 GHz and keep it there.** Many routers give both bands one name. A device then picks the band
by itself, never shows you a choice, and may move to 2.4 GHz later. Either of these ends that:

- Give the 5 GHz band **a name of its own**, and connect the Kindle or tablet to that name only.
- **Turn 2.4 GHz off**, if nothing at home needs it. Many smart plugs, printers and older devices do.

**Also:**

- 5 GHz reaches less far than 2.4 GHz. Write in the router's room, or near an access point.
- With a mesh or a repeater, the link between its boxes is Wi-Fi too, unless a cable joins them. Stay near the
  box that the router's cable goes to.
- Both devices must be on the same network. Many guest networks keep devices from seeing each other.

## The computer

- **Its own link.** With both devices on Wi-Fi, each reading crosses the air twice: to the router, then to the
  computer. A cable from the computer to the router takes one of the two away.
- **The browser.** Firefox and the Chromium browsers run the page at full speed. On a Mac, Safari runs pages
  from a plain `http` address on your network without its fast JavaScript engine, and Live view is such a page:
  scaling a whole tablet page to a window took 1.7 s of work that way against 0.03 s with the engine (Apple M5
  Pro, Safari 27), and the pen's line waits meanwhile. Safari also draws a page at most 60 times a second,
  whatever the display can do.
- **The display.** The line moves once for each picture the display shows. That is every 17 ms at 60 Hz, 8 ms
  at 120 Hz and 4 ms at 240 Hz, so a faster display takes a few milliseconds off in browsers other than Safari.
- **Picture in picture.** The page's address is plain `http`, so browsers hold back their best floating window
  until you allow it, once: Firefox in `about:config`, the Chromium browsers in `chrome://flags`. **View
  settings** shows the steps with your address filled in. Keep the original tab open while the picture floats.
  When the device's address changes, allow the new one, or give the device a fixed address in the router.
- **Watchers.** Two browsers can watch at once, and each is sent everything on its own over the same Wi-Fi.

## The device

### A Kindle

Live view on a Kindle goes over Wi-Fi; we have not tried a cable. Changing the Kindle's Wi-Fi power saving is
no cure: it ended the stutter once in one direction and once in the other, and the stutter came back.

### An Android tablet

**A short pause every few minutes is Android's.** While the screen is on, Android 11 looks for other access
points of your network: 20, 40 and 80 seconds after waking, then every 160 seconds. Nothing leaves the tablet
meanwhile. On a Supernote Manta, on a network with one name for both bands, the line stood still for 92 to
94 ms each time. Apps cannot turn this off. Android looks only on the channels where it saw your network's name
in the last hour, so a name used on 5 GHz alone gives it less to look at; we have not measured by how much.

**A USB cable** goes around Wi-Fi, and in tests the readings came as evenly as over good Wi-Fi. You need
Android's `adb` (in Google's [platform tools](https://developer.android.com/tools/releases/platform-tools))
on the computer, and USB debugging allowed on the tablet.

1. Connect the cable and turn Live view on.
2. On the computer, run `adb forward tcp:8765 tcp:8765`.
3. Open `http://localhost:8765/live` in the browser and type the code.

Run step 2 again whenever the cable was out. `8765` is Live view's usual port: if the address on the tablet
ends in another number, use that one for the second `tcp:`. Browsers treat `localhost` as secure, so picture
in picture needs no permission there, and Safari keeps its fast engine.

## Read the Latency figures

**View settings > Latency** shows how late things are, as three figures: **p50** (half are quicker), **p90**
(nine in ten are quicker) and **max** (the latest one of the last seconds).

- **Pen age at paint**: from the pen's reading to the line being drawn in the browser. This is the one you feel.
- **Page image age at paint**: the same for the finished picture that replaces the quick line. It is later, and
  you see it only as the line settling into its final look.
- **Playout delay**: how long the page holds the line back on purpose, so that readings that come unevenly still
  make an even line. It grows when the link pauses.
- **Clock uncertainty**: how far off all of these may be. Over a USB cable it is larger, because it is measured
  with new connections, which take about 45 ms there.

Judge it while you write, after the first seconds. The figures leave out the time your display takes to light
up.

| You see | It means | Do |
|---|---|---|
| p50 and p90 low and close together, max a little higher | All is well | Nothing |
| p50 low, max jumps to about 100 now and then | The link paused for a moment | On an Android tablet see [above](#an-android-tablet). Else check the band |
| p90 and max in the hundreds, Playout delay high | The link pauses all the time | 5 GHz, nearer to the router |
| Everything high in one browser only | That browser | Try Firefox or a Chromium browser |
| High for the first two seconds of writing, then fine | A known limit ([#630](https://github.com/grimoire-notes/grimoire-scribe/issues/630)) | Nothing |
| max of many seconds, once | The pen was away and came back | Nothing |

## Find the slow part

1. **Another browser** on the same computer. Better there: it was the browser.
2. **Another place**, beside the router. Better there: it was the Wi-Fi.
3. **The cable**, with an Android tablet. Better there: it was the Wi-Fi.
4. **Another computer.** Better there: it was the computer or its link.
5. If none of these helps, [open an issue](https://github.com/grimoire-notes/grimoire-scribe/issues) with the
   Latency figures, the device, the browser, and which of these steps you tried.

## Known limits

- One late burst holds the line back for about two seconds
  ([#630](https://github.com/grimoire-notes/grimoire-scribe/issues/630)).
- Safari: the pen waits for the page's 60 updates a second
  ([#632](https://github.com/grimoire-notes/grimoire-scribe/issues/632)), and stops while the picture is scaled
  ([#641](https://github.com/grimoire-notes/grimoire-scribe/issues/641)).
- Safari: picture in picture can need two presses, and is half the display's height at most
  ([#640](https://github.com/grimoire-notes/grimoire-scribe/issues/640)).

**Not measured yet:** how much Bluetooth on the device, a busy computer, a VPN or a crowded Wi-Fi channel
matter, Live view on Windows and Linux, and Wi-Fi 6E and 7 routers. If you find out, please say so in an issue.

*For contributors: a change or a finding that makes Live view smoother or less so updates this page in the same
pull request.*
