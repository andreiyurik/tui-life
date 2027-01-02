# Android app

What the phone shows, speaking and asking, building and signing. [All guides](README.md)

The phone shows what matters now and takes one line at a time. It has two places, and the buttons **Write** and **Speak** are always in reach:

- **Today**: the time left in the day with the light of the sun, the golden hour, the next event, the one thing to do, habits, money left and weight.
- **Goals**: every big goal as a mountain with its sign and its next step. A new goal takes four short questions. When every milestone is passed, or the number is reached, the page of the goal asks for the top: `I am at the top` marks it reached and shows the climb, the flag, the fireworks and how long the way took. A goal without milestones has the same words in a quiet row at the end of its page. With animations off in the phone's settings the last picture stands at once.

Days, Money and Health open with one tap from Today. Books and films, the look back at the week, the city for sun times, the daily reminder, the laptop and undo are in the menu. **Speak** turns your voice into words. They land in a line that you can read and correct. Nothing is saved or sent before you tap:

- `coffee 4.50` or `вес 81.4` is understood on the phone itself, without a laptop and without a network. You see what it becomes, and **Save** saves it.
- In **Write** any other line without a number, such as `Buy milk`, is a task as you wrote it, for the day you write on, and **Save** saves it. No laptop is needed. With a laptop "Ask the assistant instead" sends the line there.
- What you say with **Speak** is usually a request, so **Send** comes first and "Keep as a task instead" second. The same holds for a written line with numbers that the phone does not understand, such as `spent 20 on lunch and 5 on the bus`.
- The assistant of your laptop answers what you send. A line from the page of another day goes with that day beside it, and when it becomes a task it is planned for that day. What it changed, what it asks and what was not saved stands under **Asked** in the menu, and a question for you stands on Today as well. The laptop needs both `life sync` and an open Life for this: [Asking from the phone](assistant.md#from-the-phone).
- Without a laptop **Keep as a task** takes the place of **Send**. Life also understands each sum by itself when you write one per line.

Life keeps no sound. When the phone can recognise speech by itself, the sound stays on it. When it has only a speech service that may send the sound out, Life says so and asks before the first use. Once you allowed it, the menu has the row "Speech service may hear me" to take it back. The microphone is asked for at the first tap on **Speak**; without it you write. A line you have not finished stays, also after the app was closed, and a better version of a question you are correcting is kept apart from it.

Every tap that changes your data can be undone: "Undo" stays for 10 seconds, and later it is in the menu.

It installs on Android 9 or newer and is tested on Android 17. Your data stays on the phone until you join a laptop, and then goes only to that laptop. The camera is used only while you scan the code, the microphone only while it says "Listening", and sample data is never synced. The data uses the same `events/<device>/<year-month>.jsonl` files, and data from older versions of the app opens unchanged.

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

`scripts/test-on-device` runs all device tests and, while they run, a sample laptop for them to talk to, with an open Life and a stand-in for the assistant that answers from this computer. Without it the tests of the sync and of the assistant fail. Speech is played by a stand-in too, no test uses the microphone. The sample laptop holds only sample data and takes orders only from this computer and its emulators, but its `life sync` is a real one: it listens on every network of this computer and uses the servers of iroh. At the end, also after Ctrl+C or `kill`, the script stops what it started, but not the emulator.

`cargo test -p life-sync --test far -- --ignored` joins two sample devices directly and over a relay of iroh. It needs the internet.
