# Android app

What the phone shows, building and signing. [All guides](README.md)

The phone shows what matters now and takes one line at a time. It has two places and a **Write** button that is always in reach:

- **Today**: the time left in the day with the light of the sun, the golden hour, the next event, the one thing to do, habits, money left and weight.
- **Goals**: every big goal as a mountain with its sign and its next step. A new goal takes four short questions. When every milestone is passed, or the number is reached, the page of the goal asks for the top: `I am at the top` marks it reached and shows the climb, the flag, the fireworks and how long the way took. A goal without milestones has the same words in a quiet row at the end of its page. With animations off in the phone's settings the last picture stands at once.

Days, Money and Health open with one tap from Today. Books and films, the look back at the week, the city for sun times, the daily reminder, the laptop and undo are in the menu. Every tap that changes your data can be undone: "Undo" stays for 10 seconds, and later it is in the menu.

It installs on Android 9 or newer and is tested on Android 17. Your data stays on the phone until you join a laptop, and then goes only to that laptop. The camera is used only while you scan the code, and sample data is never synced. The data uses the same `events/<device>/<year-month>.jsonl` files, and data from older versions of the app opens unchanged.

You need Java 21, the Android SDK with `platforms;android-37.2` and `ndk;28.2.13676358`, and two Rust targets:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
echo "sdk.dir=$HOME/Android/Sdk" > android/local.properties
cd android
./gradlew :app:assembleRelease
adb install -r app/build/outputs/apk/release/app-release.apk
```

The release APK is for 64-bit ARM phones and is signed with this computer's debug key. An update has to be signed with the same key, or Android asks you to uninstall the app first, which deletes its data. So before you keep real data on the phone, sign with a key of your own. Keep the key and a file like this one outside the repository, or the build refuses them:

```
storeFile=life.jks
storePassword=...
keyAlias=life
keyPassword=...
```

and build with `./gradlew :app:assembleRelease -Plife.signing=/full/path/life-signing.properties`, or set `LIFE_SIGNING` to that path.

To test, start an emulator. The device tests delete the app's data, so do not run them on the phone you use:

```sh
cargo test -p life-mobile
android/gradlew -p android :app:testDebugUnitTest :app:lintDebug
ANDROID_SERIAL=emulator-5554 scripts/test-on-device
```

`scripts/test-on-device` runs all device tests and, while they run, a sample laptop for them to talk to. Without it the tests of the sync fail. The sample laptop holds only sample data and takes orders only from this computer and its emulators, but its `life sync` is a real one: it listens on every network of this computer and uses the servers of iroh. At the end, also after Ctrl+C or `kill`, the script stops what it started, but not the emulator.

`cargo test -p life-sync --test far -- --ignored` joins two sample devices directly and over a relay of iroh. It needs the internet.
