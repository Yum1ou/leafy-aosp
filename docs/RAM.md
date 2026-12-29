# How RAM was measured

## By us
29 December 2026, the Android 17 emulator with 2 GB of RAM.

1. A cold start, then the home screen with nothing open
2. Five minutes of waiting
3. "Used RAM" from `adb shell dumpsys meminfo`, three times, 15 seconds apart, and the mean of them

| | Used RAM | Of it, Zygisk and Xposed |
|---|---|---|
| Android 17, module off | 1034 MB | – |
| Android 17 with LeafyAOSP | 1189 MB | about 65 MB |

So Leafy adds about 155 MB. The same extra apps were installed both times, microG among them (about 115 MB). It was not measured on a real phone yet.

## By others
[Tech Chooser](https://tech-chooser.com/blog/ram-usage-stock-android-vs-custom-ui-study), June 2026: "OS reservation" on Android 16 phones with 12 GB, after five idle minutes. The article does not say which tool was used or how many phones there were, and we found nobody else who confirms the numbers.

Android keeps more in memory when there is more of it, so 2 GB and 12 GB devices cannot be set side by side.
