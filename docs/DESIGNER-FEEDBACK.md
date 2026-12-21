# Designer feedback

The owner's design decisions for Grimoire, in their own words, newest first within each part, dated in the
owner's time (US Central). A change that
touches one of these follows it, or asks the owner first. Grimacs and Muertris come first, as the owner asked.

Quotes are verbatim, typos included. Square brackets mark the only edits: names of other games, products and
devices studied for a design are never named in public text, so a bracket says what stood there. Each entry says
what the decision set, and where it lives.

## The guiding words (2026-12-17)

> open issues for all of them - let's get Grimacs to an incredible state for being an "app" of our "app." I want
> people to fall in love with having handwritten notes and text files side-by-side, then having the zettel-kasten
> visuals as the candy. A few more things - does the desktop app have a landscape mode? If not, it needs one with a
> keybind. Next, for Muertris - something is just off even on the last desktop build with latest version of
> Muertris, on 70 DAS (something I can definitely manage on other platforms like [another game's platform] (not to
> be named outside this chat), I still get accidental repeats to the other side, there has to be some way to get
> this to work. Think of it like a [falling-block game] player - The game's visuals are already secondary. A good
> player sees a spot for a specific piece's shape in their stack, then presses a sequence of inputs to get that
> specific spot in a specific orientation in their stack. What happens between A (seeing the spot) and B (the spot
> being occupied as envisioned) doesn't really matter, as long as that sequence can be quickly and RELIABLY be
> reproduced by a skilled or even novice player. Add a designer feedback section that quotes this prompt and any
> other design decisions I have explicitly made on Grimoire (Muertris and Grimacs especially).

Set: Grimacs issues #572 to #585 (umbrella #572); a key's own time for apps (#586) and Muertris 0.3.6, so a sequence
of keys plays the same however busy the device was; a landscape mode for the desktop app, on a key; frame-counted
auto shift in Muertris (below); this document.

## Grimacs

**2026-12-19, Evil mode, however it was turned on.** Told that Evil mode had been on in the Manta's grimacs.ini
without the owner remembering turning it on:

> Keep in mind, a user who uses Evil should get exactly what they expect when they do turn it on, regardless of
> whether that 1 was accidentally input.

Set: Evil mode gives exactly standard Evil's keys whenever it is on; an accidental toggle is never answered by
making Evil mode less like Evil; new Grimacs keys never shadow Evil's bindings (#607).

**2026-12-18, Evil mode is standard Evil.** Asked whether Evil mode should copy standard Evil's keys where Doom's
differ (C-g, SPC, Y, C-u):

> Yes, Emacs Evil mode should be essentially a copy in terms of keybinds.

and, asked about SPC as the leader:

> Standard Evil is the answer.

Set: Evil mode's keys are evil-maps.el's at Evil's defaults; C-g is keyboard-quit and leaves insert state alone; SPC
is evil-forward-char, and a leader comes only from the init file's `evil-set-leader`; Y yanks the line; C-u is
universal-argument (`evil-want-C-u-scroll` and `evil-want-Y-yank-to-eol` bring Doom's back); what Grimacs cannot
have is named in docs/GRIMACS.md section 2.9 (#607).

**2026-12-17, a blank line before a new heading.** Asked whether a new heading should always get a blank line:

> However it works in emacs.

Set: a new heading gets a blank line when the heading it follows has one, as Emacs does by default
(`(heading . auto)`, #570).

**2026-12-17, blank lines between entries.**

> Grimacs should default have the support for the added lines.

Set: M-RET puts a blank line before a new list item, and before a new heading when the one it follows has one
(`org-blank-before-new-entry`, default `((heading . auto) (plain-list-item . t))`, #570).

**2026-12-17, the Markdown editor stays.** Asked whether Files should open text notes in Grimacs in place of the
Markdown editor:

> Nevermind - Leave the markdown editor, it's actually more intuitive for those who manage their files through...
> Well the files.

Set: Files opens a text file in the Markdown editor; Grimacs is its own app.

**2026-12-17, the look of DONE.**

> also make the todo item "DONE" state have a gray background - it's shaded in my emacs

Set: DONE is black on a light gray badge (#569).

**2026-12-17, text size on the fly.**

> and I would like the next grimacs version to have CTRL/CMD + '+' & '-' for font size changes on the fly

Set: Ctrl or Command with `+` and `-` change the text size (#569).

**2026-12-17, S-TAB.**

> What I meant was - in emacs, I thought shift + tab would collapse everything even if my cursor is inside the 3rd
> level header with a 2nd and 1st all open above it. Is that true?

Set: S-TAB cycles the whole buffer from anywhere, as `org-global-cycle` does (#569).

**2026-12-16, the on-screen keyboard.**

> I just want an icon which summons the on-screen keyboard OFF by default for every single version, that can be
> used in the event of a lack of keyboard or similar input device to still activate it

Set: Settings > Controls > "On-screen keyboard in Grimacs", off by default everywhere (#563).

**2026-12-16, indenting.**

> grimacs still has some quirks that make it less fun to use - including the lack of indenting for different levels
> of headers and text under them

Set: org-indent, the visual indent of each level and its text (#560).

**2026-12-16, vanilla Emacs first.**

> Take those options and implement as many as you can that are in vanilla emacs

Set: the editing, structure, dates and agenda, tables, refile and export batches (#550 to #555); org-roam-only
items and spell check left for later.

**2026-12-16, a readme, subtler fonts, org-pretty on typed stars.**

> Keep the details out for now, there should just be a readme. also i can't get the org pretty symbols working when
> entering asterisk manually - not only that but the metadata for a new org file simply isn't visible. The fonts are
> also default too big esp for headers. Make them subtler

Set: docs/GRIMACS-README.md; org-pretty on stars as they are typed; the new-note header shown; a smaller default
size and subtler headings.

**2026-12-16, Grimacs on Windows.** Told that C-x d and C-x C-f reach only Notes on Windows:

> no it's fine - just remember it's in that state

Set: Windows Grimacs stays Notes-only until asked.

**2026-12-15, files and the init file.**

> grimacs on mac C-x C-f for find/create file is not possible because the file manager isn't tailored to pc - it
> should work as if someone was using emacs

> and we need an actual config file for grimacs if it's going to act so much like emacs - it has to be
> straightforward, but powerful

Set: C-x C-f and dired reach the computer's files on the Mac and Linux; the init file (docs/GRIMACS-INIT.md).

**2026-12-14, vanilla keys, org-pretty, dread, the apps bar.**

> 3. Grimacs' exit sequence should be C-x C-c like vanilla. I also want "org-pretty" to be working and actually
> auto display the fancy flowers instead of the formatting underneath. It would also be nice if a version of dired
> could be on C-x d - if it needs a name call it dread.

> 5. Make grimacs appear in the apps bar, not just in all apps.

Set: C-x C-c leaves; org-pretty on by default; dread on C-x d; Grimacs on the home row.

**2026-12-12, what Grimacs is.**

> A tongue in cheek "emacs" COPY (better than a port for reasons) "grimacs or similar" -- should have the markdown
> features you already have, but start in a fun menu modeled after my current emacs config, and keybindings/we
> else. I want it as a widget that is fully capable of creating, managing, and mimmicing org roam (even better if
> notebook pages could be linked, and if there could be crossover between the two sides in an elegant way.

Asked how it should be built, the owner chose: notes in both formats, Markdown and Org ("Both"), and a built-in app
("Built-in app").

> can we go ahead and make an icon for grimacs? i want it to have the same "spirit" as my current emacs has (the
> evil doom creature one) either in pixel art, or more gothic in design.

Set: Grimacs (#492), its start screen after the owner's Emacs dashboard, org-roam nodes and links to notebook pages,
and the horned-book icon the owner picked.

## Muertris

Muertris is a falling-block game in Grimoire's Package Store (github.com/ganten1998/muertris). Its own
docs/DESIGN.md keeps the same words.

**2026-12-17, frame-counted auto shift.** Offered, for the repeats at DAS 70: a tap meter (A), auto shift counted in
frames as a choice (B), and a higher DAS (C):

> Do the frame counted DAS - It's standard and it may just fix the feel. I will mess further with the DAS but set
> the default at 100.

> A, B, C, but the frame DAS is just how the app has to work now, no option.

Set: auto shift counts whole frames of a 60th of a second, always, with no setting for it: a direction repeats at
the first frame at least DAS after the frame that saw its press, so a tap shorter than DAS never repeats (the
same for ARR and DCD). DAS is 100 ms by default; a tap meter on the Handling page shows how long one's taps are
(Muertris 0.3.7, engine 5).

**2026-12-17, the Kindle.**

> Ok -- I have been testing. The gameplay experience is different for sure on Kindle. I tried with 50ms and 100ms
> screen time (I'm not sure that 50ms is even possible for the kindle?) and even with a higher DAS of 100 ish, I
> would still get accidental holds of keys registered by Muertris when rapidly double or triple tapping a key - I'm
> fairly certain this is on the software end, and can be addressed, no? Additionally, when the ghost piece moves
> over a placed piece that has a "hump," for a frame or two, the ghost piece morphs into something else - a
> different shape. Noticeable mostly on the kindle. Let's make the best possible Muertris experience we can - It's
> a staple of the app store now.

Set: a key read late is played when it happened (0.3.5, 0.3.6, #586); a drawing pass waits until the last fast
refresh has shown, so the ghost is never seen half drawn (#567).

**2026-12-16, handling defaults and an arcade style.**

> Next set the default DAS 70ms and the default ARR instant. Also take a look at if buffering a direction before
> piece spawn should affect placement (inspo [three other games, not named] (include a [an arcade series] control
> style while you're at it.)

Set: DAS 70 ms and ARR 0 by default; a direction held before entry moves the piece at entry; the Arcade control
style (0.3.4).

**2026-12-16, into the Store.**

> let's put muertris on the app store

Asked how, the owner chose "Rewrite history, then go public" and "Now, on 2.3.0 and later". Set: the public
repository and the Store entry (0.3.3).

**2026-12-16, lower handling defaults.**

> change the default handling values to lower as well in muertris

**2026-12-15, the next pieces and the top.**

> in muertris, I need a setting for the size not just of the hold, but the next pieces - they aren't colored, so
> they must be bigger so peripheral vision can handle them. Also reaching the top seems dodgy - I had a square mino
> near the top with one line of space and it said fin - likely because the next piece couldn't "spawn" - in modern
> titles, they can spawn above, but have to end below the top boundary.

Set: Looks > Next size; a piece enters above the well and ends only when its entry place is taken (0.3.2).

**2026-12-15, menus, logo, borders, skins.**

> the millisecond values for handling must be text fields -- smashing the plus minus is a hassle. next - center every
> menu - horizontally and vertically -- then design a logo for muetris - inspired by the "Grimacs" Ascii - Give me 10
> takes of your best effort and let me choose via a slideshow on desktop. Also - the centered elements can and
> should have an ornate design for borders as well as textures for the wallpaper.

> Also when paused - Resume stays black-focused even when the selection is moved to quit to menu - they both become
> highlighted. and if not already, we need options for hold piece size and placement on the hud

> also the calavera theme is a big miss - just do other shapes and symbols/patterns for another skin

> the finish screen needs centering too!!

> oh and the calavera behind the grid doesn't go a way for a while - it interferes with draw - just make the grid not
> have a background

> Gotico is the best - I just wish there were more bells and whistles on the screen borders - maybe an ornate border?

> border 8

Set: typed millisecond fields; every menu centred both ways; the Gotico logo; the Verja screen border (default);
no skulls, skeletons or bones anywhere, in skins, ornaments or logos; the well has no background, ever (0.3.0 to
0.3.2).

**2026-12-15, pace.**

> Also is 100ms the lowest screen frequency we can set? Muertris was sluggish last time.

Set: Screen pace down to 50 ms where the host allows it (0.2.2).

**2026-12-14, the Supernote.**

> 2. Muertris is playable, but pieces seem to slide out of control even with different handling settings. Also the
> menu buttons can be less long - centered means everything - and the game mode names when playing look bad with the
> gothic font. Fix those please.

Set: one short centred column of menu buttons; mode names in the game's own pixel capitals (0.2.1).

**2026-12-12, speed and the UI.**

> I want Muertris to be faster - it's laggy on input i think

> while i test, redo the UI - the skulls under the line or whatever are weird, and any toggle is highlighted black
> over the switches drawn, making them obscured. Next, make the main menu centered on the page - it doesn't need to
> be top bound. Since we have back buttons already, ESC shouldn't escape all the way to the Main grim menu, it should
> activate the back key. Next the 100ms screen pace is better, but not good enough for semi-real [falling-block]
> play, esp if we planned multiplayer. Additionally there should be a default skin which differentiates the colors
> with approximate grayscale equivalents - or just make them colored in case of a color port down the line.

Set: Esc is Back in the app; a key is drawn at once; the Tones skin (its own palette, by tone) as the default
(0.2.0).

**2026-12-12, the game.**

> Continue and finish muertris - the inspiration (unspoken) is [another game, not named], so it should have modes,
> and minimal graphics + pleasing sound if any at all. It must also have standard competitive [falling-block]
> toggles in settings. DAS, ARR, ghost piece on or not, so forth, and it must be compatible with basic competitive
> [falling-block] commands on the keyboard the user is connected to, on both platforms.

> muertris is fine

Set: eight modes, the handling settings, a Grimoire app package for every device; the name stays.

**2026-10-27, the brief.**

> an app which more or less uses its [Grimoire's] aesthetic/design philosophy, and reuses grimoire's controller
> connectivity/bluetooth and anything else that would help it -- Muertris -- same package handling and update
> system, a [falling-block] clone that is meant to play as good and as fluid as we can get it on an actual scribe
> screen (careful about refreshes and when to do them and knowledgeable about limitations. Needs counter and non
> counterclockwise rotation, hold, soft drop, hard drop, and adjustable visuals and das arr etc values within
> reason.

> ALL RUST all from the new get-go

## Grimoire

**2026-12-18, Live view's warmth and brightness.**

> is there a way to have live view on the manta store a Preferred Warmth and Brightness level? It's frustrating that
> every time I reconnect, I have to change it from the gross default. Also - change the default to 90 Brightness and
> warmth at halfway.

Set: the device keeps Live view's Warmth and Brightness (settings.ini `live_warmth`, `live_brightness`) and gives them
to every viewer at each connection; moving either slider, or "As on the Kindle", in any paired viewer saves the
choice there. Where nothing is kept, Brightness 90% and Warmth halfway, 12 of 24 (#604).

**2026-12-14, keys and controllers everywhere.**

> 4. The whole app must be navigable via keyboard/controller now - With the games + Markdown usable, the manta will
> be in different places physically for different use cases - intuitive keyboard nav with arrow keys in all menus
> should be strong.

Set: keys and controller navigation through every menu (#526).

**2026-12-14, the layout builder.**

> 1. LAYOUT BUILDER: It's ok, but slightly confusing to use, and wasn't able to figure out how to make my first use
> case functional. I wanted to take a layout, customize it, then have it take up the center of the screen (probably
> with another layout in the margins, or better - a bunch of patterns that could be used as the "background" would
> be nice.

**2026-12-12, the layout builder's aim.**

> And build the custom layout builder - it should sit to the left of Custom music -- to round out the page which
> will now be perfect 6 by 3. It has to be able to mix and match layouts (use different ones on different spots of
> the new layout to be generated - include support for planner design, and think of expandability in mind - this
> should be a feature we are PROUD of having.

**2026-12-10, Live view and the menus.**

> 2. I don't really like that there's a readout for who is watching the screen that is non-dissmissable - it should
> just have the normal toolbar icon, yes? ... 4. i like the new one finger swipe navigation for the newer places i
> asked for (main menu) but I do not think there should be a visible press highlight - it's visually disruptive and
> frustrating to activate if you intend to swipe after your tap - it can just be silent there like it is when one
> finger pressing in pages view for example. 5. pull the manta and let's use the 5 stickers i made as defaults
> shipped with the app

**2026-12-08, the text editor.**

> keyboard confirmed working for the shortcuts and markdown - but we need undo/redo on both (ctrl+z AND ctrl+shift+z
> and basic selection/line navigation + Alt+Backspace or arrow = whole word travel. Also a plus for finding other
> essential markdown features we should include as a bare necesseties launch for the editor.

Asked which Markdown basics, the owner chose "Tab / Shift+Tab indent, Code display, Ctrl+B / Ctrl+I, Find in note".

**2026-12-08, tools, stickers and Back.**

> Also, can the symmetry feature be used with a live draw? ... The symmetry feature needs this, as users are
> actively changing course based on what they see reflected - if they could picture it already, some people would
> just do the extra effort.

> I think that the sticker creation needs a keyboard prompt for name - it's faster with the auto naming, sure, but
> putting the name in right when you make the actual sticker itself just makes more sense. Make sure it's the case
> in the Pixel art editor as well. This one justifies a look - does every new menu / tool change have a
> corresponding hotkey for use with the bt controllers or keyboard and at least make sure that the controls are
> wireable for any newer features.

> shader tool and highlighter should be exempt for now from the self stroke - crossing behavior. ... should someone
> spend 30 minutes on a sticker only to accidentally press "place" with palm as they are lifting from the last
> stroke they did, their progress will die as a result. What's new looks good but I found a poor choice route: Apps
> --> About --> Land in the about page like you should. Press back from this menu and -- it instantly takes you
> "back" to the SETTINGS menu when the previous menu was actually the apps menu.

Set: symmetry while drawing; a name prompt when a sticker is made; every new tool and menu reachable by a key and
a controller; Back returns where it came from.

**2026-12-05, Spray in, the fountain pen out.**

> Below the writing is the "spray" tool, which needs an implementation in grimoire as well -- it also pools when
> still, and draws the dots as it moves along - not all at once - so it "pops" in. To make room for spray, we can get
> rid of another candidate - i feel the fountain pen should go - it's weakest, and not only that, it's not a fountain
> pen in practice.

**2026-11-30, the Ink pen.**

> new tool is "Ink Pen" just like the ink pen in [the device's own notes app] ... just need the overall feel, then it
> should replace the fineliner's spot and also become the default tool (it already lines up as fineliner is middle
> in the tool picker)

**2026-11-26, the status bar and the home row.**

> the status bar is too small at its smallest setting. make it bigger. next, reorder the items: Files, Package
> Store, Share, and remove the settings option-one already exists in the top right. then make those first three
> items pinned, with user apps/packages coming after it. I also want the bat icon back with its normal functionality

**2026-11-13, the Supernote port.**

> keep my menu, just tailor it yourself, get rid of the kindle word everywhere, and if there's a sleep setting that
> can't be touched, leave it.

**2026-11-09, wallpaper without KOReader.**

> i want a standalone grimoire set wallpaper -- no koreader folder for the non koreader version.

**2026-11-05, What's new.**

> new rule -- no don't show this again, just a "Dismiss" and every update with changes by default has at least a
> basic what's new. For releases I'll still ask to vet more and make more changes to the note.

**2026-11-03, imports.**

> note that i don't want imports gated by koreader anymore - the user should be able to simply place in a directory
> grimoire searches for as well.

**2026-11-02, the grid.**

> is the standard grid we have adjusted with the kindle's display size? i want it to match so each line is as close
> as possible to a real seyes notebook.
