 **LeafyAOSP**

What if you could have everything you need from a custom ROM, but clean, pretty and consistent? One module for LineageOS, built in Rust

[![LeafyAOSP trailer](docs/media/trailer.webp)](docs/media/trailer.mp4)

*Click it to watch the whole trailer, with music*

> This is an early preview. It runs on its first real phone, a Redmi 8A with 2 GB of RAM, but that's the only one so far, so back up your files first and keep your ROM's boot image

##
 **Design**

Material 3 Expressive, coloured by your wallpaper. Everything has a transparent, blurred background, and you can customise every part of that blur. Every animation is a buttery-smooth spring

| | |
|---|---|
| ![Home screen](docs/media/home.webp) | ![Lock screen](docs/media/lock.webp) |
| ![Quick settings](docs/media/panel.webp) | ![Music](docs/media/music.webp) |

* **Lock screen**: Hold it and swipe between whole looks, with dozens of clocks you can move, scale, rotate and stretch however you like
* **Always-on display**: Your wallpaper, lyrics and even wallpaper effects, as bright and as smooth as you want
* **Quick settings**: Move everything, resize the media player and the tiles, turn the sliders upright. The short and the full panel are arranged separately, and notifications can have a panel of their own
* **Home screen**: Smart categories, a list, tiles or bubbles, and five styles of recent apps
* **Status bar**: Customisable, with a live pill for music, timers and downloads
* **Keyboard**: Suggestions in your phone's languages and English, your favourite emoji, and an optional number row and toolbar with clipboard history. Slide along the space bar to move the cursor

##
 **Everything where you'd look for it**

No extra app for tweaks. Everything sits in Android's own Settings, in the category you'd expect

* **Sound**: An equaliser, wider stereo, headphones that sound like speakers and a better phone speaker, remembered for each device. AirPods, Beats, Nothing and CMF headphones show their battery and noise control, and a USB DAC can get your music untouched
* **Privacy**: Apps you install don't see each other. Lock or hide any of them behind your fingerprint, cover its notifications until you confirm it's you, or give it empty contacts and storage. A second PIN can restart the phone, erase it, or open a space that looks like somebody else's phone. Files built like the apps that steal codes and money get a warning before you install them, though it's no antivirus
* **Battery**: Deeper sleep for apps you rarely use, a battery saver you set up yourself, battery health and cycles
* **Apps**: Dark theme, your font, full screen or a transparent background for any app you pick, all on its info page, and you can uninstall nearly everything
* **Nothing phones**: Our own Glyph lights that fade smoothly through every zone, for music, calls, charging, volume and timers
* **Root and modules**: APatch, Zygisk and Xposed, all in one place

##
 **Apps**

Phone, messages, camera, gallery, browser, music, files, calendar, clock, notes, calculator, recorder, weather and a task manager come with it

The rest is one tap away in the store: our mail, maps, translator, a small office (documents, sheets, slides, PDFs), drawing, film and music editors and a few games, plus apps from F-Droid, IzzyOnDroid, GitHub and Google Play (no account needed), microG, and root and Xposed modules

##
 **Performance**

* **One library**: The built-in apps share a single Rust library, so the whole module is only about 56 MB
* **No wasted frames**: Nothing moves, nothing is drawn. Blur is only redone when something under it changes
* **Small parts**: The home screen takes about 20 MB of RAM, the service behind the settings 2.5 MB

RAM the system uses with nothing open:

| System | RAM used | Phone's RAM |
|---|---|---|
| Android 17 | 1.0 GB | 2 GB |
| **Android 17 with LeafyAOSP** | **1.2 GB** | 2 GB |

*Both measured by us on the same 2 GB emulator, [this way](docs/RAM.md). We leave other systems out: the numbers we found come from phones with 12 GB, and Android uses more when there is more*

##
 **Leafy next to the others**

| | **LeafyAOSP** | LineageOS 24 | AxionOS | HyperOS | One UI | Nothing OS |
|---|---|---|---|---|---|---|
| Android 17 | yes | yes ¹ | yes ³ | HyperOS 4 ⁴ | One UI 9 ⁶ | Nothing OS 5 ⁷ |
| How you get it | a module on LineageOS | an image for each phone | an image for each phone ³ | comes with the phone | comes with the phone | comes with the phone |
| Phones | any with LineageOS 24 and 64-bit ARM | 174 at the start ¹ | its own list ³ | Xiaomi | Samsung | Nothing, from Phone (2a) ⁷ |
| Years of new Androids | as long as LineageOS | as long as someone builds it | as long as someone builds it | 4 ⁵ | **7** in the best models ⁵ | – |
| Blur | everywhere, set your way | what Android has | – | the whole system ⁴ | – | – |
| Ads in the system | none | none | – | yes, can be switched off ⁸ | – | – |
| Passes strict Play Integrity | no | no ² | no | **yes** | **yes** | **yes** |
| Camera processing | several frames joined, the same for every phone | – | – | **tuned for each phone** | **tuned for each phone** | **tuned for each phone** |
| Who is behind it | one person | a large team | volunteers | **a company** | **a company** | **a company** |

*Checked on 29 December 2026; – means no source was found. ¹ [9to5Google](https://9to5google.com/2026/10/12/lineageos-24-launches-based-on-android-17-with-app-redesigns-and-simple-flash-tool/) ² [LineageOS](https://lineageos.org/PlayIntegrity) ³ [AxionOS](https://github.com/AxionAOSP/android) ⁴ [Beebom](https://gadgets.beebom.com/guides/xiaomi-hyperos-4-features-list) ⁵ [Dr.Fone](https://drfone.wondershare.com/android-xiaomi/how-does-xiaomi-hyperos-compare-to-samsung-one-ui-and-stock-android.html) ⁶ [SamMobile](https://www.sammobile.com/news/samsung-announces-official-one-ui-9-rollout/) ⁷ [Android Authority](https://androidauthority.com/nothing-os-5-0-3702682) ⁸ [Gizmochina](https://www.gizmochina.com/2026/02/17/how-to-turn-off-ads-in-xiaomis-hyperos-system-apps/2/)*

##
 **Installation**

You need a phone with LineageOS 24

**No root yet? (recommended)** Install `leafy-root.apk` from [releases](https://github.com/Yum1ou/leafy-aosp/releases). The app guides you through everything, it's similar to rooting with any other root manager

**Already have APatch?** Install `LeafyAOSP-…-arm64.zip` from [releases](https://github.com/Yum1ou/leafy-aosp/releases) as a module and **restart twice**

Something went wrong? If the phone fails to start three times in a row, Leafy turns itself off. Removing the module takes everything back, along with the data of Leafy's apps

Want to build it yourself? Run `python3 tools/build.py module`, you'll need Rust, a JDK and the Android SDK and NDK

##
 **Credits**

* **Yumiou**: For the vision and ideas that make the perfect phone, defining what every pixel should look like and how it should behave, and testing every prototype
* **takyon303**: For helping with development of [LeafyUI](https://github.com/Yum1ou/leafy-ui), and for Phosphor icons

This project would not have been possible in this timeframe without the help of AI coding assistants:
* **Claude Opus 5.6**: For writing LeafyAOSP
* **DeepSeek 4.1 Flash**: For the first prototype
* Those who worked on [LeafyUI](https://github.com/Yum1ou/leafy-ui#readme), which all of this stands on

And thank you to everyone whose work you can see here: the full list with licences is in [CREDITS](docs/CREDITS.md)

LeafyAOSP is under the [GPL 3.0](LICENSE)
