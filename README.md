 **LeafyAOSP**

What if one module turned LineageOS into a ROM of its own? [LeafyUI](https://github.com/Yum1ou/leafy-ui) for the phone: one look, one glass and one set of sliders for the whole Android, built in Rust

[![LeafyAOSP trailer](docs/media/trailer.webp)](docs/media/trailer.mp4)

*Click it to watch the whole trailer, with music*

> **0.1 is a preview**: everything was built and tried in the emulator with Android 17. No real phone has run it yet, so keep a copy of your files and the original boot image

##
 **Design**

Material 3 Expressive, coloured by your wallpaper, on glass you set with one slider: apps, panel, notifications, volume, power menu, keyboard, dialogs, recent apps and Android's own Settings. Every animation is a spring that takes over the speed of your finger and can be caught halfway

| | |
|---|---|
| ![Home screen](docs/media/home.webp) | ![Lock screen](docs/media/lock.webp) |
| ![Quick settings](docs/media/panel.webp) | ![Music](docs/media/music.webp) |

* **Lock screen**: Hold it and slide between whole looks. Dozens of clocks, moved, turned and stretched freely, behind the person in the photo or made of glass
* **Always-on display**: Wallpaper, brightness, lyrics, wallpaper effects at the frame rate you choose
* **Panel**: The short and the full one arranged separately, one panel or two, tiles with their own small lists
* **Home screen**: Pages, a list with the alphabet, tiles or bubbles, five ways for the recent apps to lie
* **Status bar**: What goes on now in the middle of it: the song, a download, a timer, the charger

##
 **Everything where you would look for it**

There is no extra app for tweaks. The options are in the categories of Android's own Settings, next to what was there before

* **Sound**: Equaliser, stereo width, headphones that sound like speakers, better built-in speakers, each output with its own effects, a DAC fed past Android's mixer, battery and noise control of AirPods, Beats, Nothing and CMF headphones
* **Privacy**: Pretended contacts and photos, sensors off for one app, USB for charging only, a restart when the phone was not unlocked for hours, a PIN after the fingerprint, Google apps kept out without mistaking microG for them
* **Battery**: Deep sleep, rarely used apps asleep deeper, what the battery saver does chosen one by one, health and cycles
* **Apps**: Dark theme or see-through pages for each app separately, everything with an icon can be uninstalled
* **Nothing phones**: Our own Glyph lights with every zone fading smoothly: music, calls, charging, volume, timer
* **Root and modules**: APatch, Zygisk and Xposed in one place, light and hidden

##
 **Apps**

Phone, messages, camera, gallery, browser, music, files, calendar, clock, notes, calculator, recorder, weather, a system monitor, a keyboard and a home screen come with it. The store brings the rest: apps of ours (mail, maps, documents, sheets, slides, PDFs, vector drawing, film and music editors, a translator, games), F-Droid, IzzyOnDroid, GitHub, Google Play without an account, root and Xposed modules, itch.io, Game Jolt, and retro games from an address you give

##
 **Performance**

* **One library**: The seventeen basic apps share a single Rust library, together about 56 MB with everything the module brings
* **Nothing moves, nothing is drawn**: Blur is redone only when something under it changes, effects stop on a still phone without music
* **Small parts**: The root service takes 2.5 MB of memory, Zygisk 1.2 MB, the home screen 20 MB (measured in the emulator)

##
 **Leafy next to the others**

| | **LeafyAOSP** | LineageOS 24 | AxionOS | HyperOS | One UI | Nothing OS |
|---|---|---|---|---|---|---|
| Android 17 | yes | yes ¹ | yes ³ | HyperOS 4 ⁴ | One UI 9 ⁶ | Nothing OS 5 ⁷ |
| How you get it | a module on LineageOS | an image for each phone | an image for each phone ³ | comes with the phone | comes with the phone | comes with the phone |
| Phones | those with LineageOS 24 and 64-bit ARM, none tried yet | 174 at the start ¹ | its own list ³ | Xiaomi | Samsung | Nothing, from Phone (2a) ⁷ |
| Years of new Androids | as long as LineageOS | as long as someone builds it | as long as someone builds it | 4 ⁵ | **7** in the best models ⁵ | – |
| Glass | everywhere, one slider | what Android has | – | the whole system ⁴ | – | – |
| Ads in the system | none | none | – | yes, can be switched off ⁸ | – | – |
| Root, Zygisk, Xposed | built in | no | no | no | no | no |
| Passes strict Play Integrity | no | no ² | no | **yes** | **yes** | **yes** |
| Camera processing | several frames together, for every phone the same | – | – | **tuned for each phone** | **tuned for each phone** | **tuned for each phone** |
| Who is behind it | one person | a large team | volunteers | **a company** | **a company** | **a company** |

*Checked on 29 December 2026; – means no source was found. ¹ [9to5Google](https://9to5google.com/2026/10/12/lineageos-24-launches-based-on-android-17-with-app-redesigns-and-simple-flash-tool/) ² [LineageOS](https://lineageos.org/PlayIntegrity) ³ [AxionOS](https://github.com/AxionAOSP/android) ⁴ [Beebom](https://gadgets.beebom.com/guides/xiaomi-hyperos-4-features-list) ⁵ [Dr.Fone](https://drfone.wondershare.com/android-xiaomi/how-does-xiaomi-hyperos-compare-to-samsung-one-ui-and-stock-android.html) ⁶ [SamMobile](https://www.sammobile.com/news/samsung-announces-official-one-ui-9-rollout/) ⁷ [Android Authority](https://androidauthority.com/nothing-os-5-0-3702682) ⁸ [Gizmochina](https://www.gizmochina.com/2026/02/17/how-to-turn-off-ads-in-xiaomis-hyperos-system-apps/2/)*

##
 **Installation**

You need a phone with LineageOS 24 and an unlocked bootloader. Keep the original boot image: it brings everything back

With APatch already there: install `LeafyAOSP-…-arm64.zip` from [releases](https://github.com/Yum1ou/leafy-aosp/releases) as a module and restart twice

Without root: install `leafy-root.apk`. It takes the kernel of your ROM, adds root to it on the phone itself and tells you the one fastboot command to write it. After the start it installs the rest

Something went wrong? After three starts that fail in a row Leafy switches its changes off, then itself. Removing the module removes everything

To build it yourself: `python3 tools/build.py module` (needs Rust, the Android SDK and NDK and a JDK, see the top of the file)

##
 **What it cannot do**

* Make a banking app that wants strict Play Integrity believe the phone is untouched: no stolen keys here
* Harden memory and the kernel the way GrapheneOS does: that takes a whole system, not a module
* Take pictures like a Pixel: the frames are put together well, but no phone's camera was tuned by hand

##
 **Credits**

* **Yumiou**: For the vision and ideas that make the perfect phone, defining what every pixel should look like and how it should behave, and testing every prototype
* **takyon303**: For helping with development of LeafyUI, and for Phosphor icons

This project would not have been possible in this timeframe without the help of AI coding assistants:
* **Claude Opus 5.6**: For writing LeafyAOSP
* **DeepSeek 4.1 Flash**: For the first prototype
* Those who worked on [LeafyUI](https://github.com/Yum1ou/leafy-ui#readme), which all of this stands on

And thank you to everyone whose work you can see here: the full list with licences is in [CREDITS](docs/CREDITS.md)

LeafyAOSP is under the [GPL 3.0](LICENSE)
