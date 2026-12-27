# Testing Windows games on a Mac

Thank you for testing. This is a test version of Hydra with **Hydra Rebel 0.0.1**, the part that runs Windows games on a Mac. Rebel tries every Windows game. Many will not work yet, and a log of a game that fails is as useful as one that runs.

## What you need

- A Mac with an M1 chip or newer. Intel Macs don't work.
- macOS 26.4 or newer.
- About 2 GB of free space, and from 1 GB up to 9 GB more for each game, besides the game itself.

## Install

The app is signed by us, but Apple hasn't checked it. macOS will therefore refuse to open it on a Mac other than the one it was made on. If that happens, choose **Done** and tell the person who asked you to test. Don't switch off any protection of your Mac for it.

1. Open the `.dmg` file and drag **Hydra Mac Test** to Applications.
2. Open it from Applications.

You need nothing else: no Xcode, no Rosetta and no other program.

The test version has its own data. It doesn't change another Hydra on your Mac, and it doesn't update itself.

## Add a game

1. Copy the game's Windows folder to your Mac.
2. In Hydra, open **Library** and choose **Add game**.
3. Choose **Browse** and pick the game's `.exe` file. Give it a title and choose **Add Game**.
4. Open the game's page and choose **Play**.

macOS may ask whether Hydra Mac Test can use your Downloads or Documents folder, or an external disk. Choose **Allow** if the game is there, or the game won't start.

You don't need a Hydra account for this.

The first start of each game takes longer, because Hydra prepares a small Windows folder for it. The picture may also stutter in the first minutes. A new Direct3D 12 game can take much longer: see below.

## What to expect

- **Some games won't start, or will close or look wrong.** Hydra then tells you what it knows. **Try other graphics** starts the game with another way of drawing.
- **The first start of a new Direct3D 12 game can take very long** while the game prepares its shaders. Resident Evil Requiem took 64 minutes on a Mac with an M4 Pro. This happens once per game. Leave the game open, connect the charger and keep the Mac awake until it is done: Hydra stops it from going to sleep by itself, but closing the lid still does it.
- **Don't lock the Mac while a game runs.** While a Mac was locked with its lid closed, macOS played no sound, and films in games then never ended. The sound comes back when you unlock the Mac. If a film still hangs after that, close the game and start it again.
- **Some games need an account of their own**, as on Windows. DOOM Eternal, for example, asks for a Bethesda account.
- **Online games with an anti-cheat mostly don't work.** Hydra warns you before it starts one. The anti-cheat can take Rebel for cheating and **ban your account**, so don't use an account that you want to keep.
- **Your account counts.** If you sign in to Hydra, playtime, achievements and cloud saves work as in Hydra on Windows and Linux. If you played on two devices and both have a newer save, Hydra doesn't start the game or replace a save until you choose one. Keep a copy of saves that matter to you.
- **A game that hangs** can always be ended with **Close game** on its page. You lose what it didn't save. When the picture stands still, wait 20 seconds before you close the game, so that the log shows it, and export the logs afterwards. A game that runs on without a window soon stops counting playtime.
- **Games that need Steam** need the Windows version of Steam. You can install it in **Settings > Compatibility** and sign in there.
- **Steam starts the games that it installed.** Hydra doesn't start such a game itself. Before the game starts, **Steam may update it, and sync its saves with Steam's cloud**. The first time it may also install more and ask you to accept a licence: look for its window. None of that counts as playtime. If you cancelled something in Steam's window, or don't want to wait, choose **Stop** in Hydra's small launch window.
- **Copy your saves before you play a Steam game here.** Hydra keeps Steam's list of synced saves separate for each game's Windows folder, so that Steam doesn't take saves that aren't in a new folder for deleted ones. This has been tested with a program that stands in for Steam, not with Steam itself. When you close a game, give Steam up to a minute to finish its sync.
- **To turn Steam off for one game**, open the game's options, choose **Compatibility** and turn off **Start Windows Steam with this game**. Hydra then starts the game itself: nothing is updated or synced, but some games don't run without Steam.
- **Free space.** Hydra keeps prepared graphics for each game, up to 8 GB for a very large one. The game's **Compatibility** options show how much, and can delete it.

## Send us the logs

1. Play, or try to.
2. Open **Settings > Compatibility** and choose **Export logs**.
3. Say how the last game went, and add a note if you like: what you saw, and at what time. Both go into the file. Hydra takes names it knows out of the note too, but don't write any.
4. Save the file and send it to the person who asked you to test.

Hydra never sends the logs itself. They hold your Mac's model, the macOS version, the game's name and files, what went wrong, and how fast it ran. Hydra takes out your user name, account names, passwords and tokens. No filter is perfect, so look through the file before you share it in public.

The logs stay on your Mac for up to 30 days. To stop them, turn off **Keep a log of each run of a Windows game** on the same page.

## Remove it

Delete Hydra Mac Test from Applications. Its data, with the Windows folders of your games and **the saves in them**, is in `~/Library/Application Support/hydralauncher-mac-test`. Copy the saves you want before you delete that folder.

## What it is made of

Hydra Rebel is built on Wine (LGPL) and FEX (MIT). It draws with DXMT, mtld3d, D9MT, DXVK, vkd3d-proton, KosmicKrisp and MoltenVK. Their licenses are inside the app, in `Contents/Resources/wine/share/licenses`. The source code comes as `hydra-wine-0.0.1-source.tar.zst`, next to the `.dmg` file.
