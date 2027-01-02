# Changelog

What changed in each release of Unabridged. The release workflow copies a version's section into its GitHub release notes.

Add each change to **Unreleased** when it lands. When tagging, rename that heading to the version (for example `## 0.3.6`) and start a new empty Unreleased section above it.

## Unreleased

- **Your sign-in is kept in the keyring on Linux.** With GNOME Keyring, KWallet or another Secret Service running, Unabridged keeps your Audible sign-in there instead of in a plain file, and moves an existing one over. If the keyring can’t be used, it tells you and asks before saving a new sign-in in a file.
- **Choose what syncs, on desktop and Android.** A new Sync section in Settings has a switch each for Audible and Audiobookshelf. Turn one off and your place, finished marks, bookmarks and listening time stay on this device, so people sharing an account don’t move each other’s books. Everything still syncs unless you turn it off.
- **Your whole library on one page. 📚** On desktop, Library now lists every book below the ones you’re listening to.
- **Mix filters.** Show just the books you haven’t started, are partway through, haven’t finished or have finished, and only the downloaded ones or the rest. On desktop they work together now, as on Android, and Android gets **Unfinished**.
- **Tidy what you’re listening to.** Choose **Remove from Still listening** in a book’s menu, or **Remove from Continue listening** on Android. Your place is kept, and the book comes back when you play it.
- **Hide books.** Choose **Hide from library** in a book’s menu. Search still finds it, and the end of your library leads to your hidden books.
- **Do it for several books at once.** Choose **Select** in a book’s menu (press and hold the book on Android), pick more, then download, finish or hide them together. Undo takes the whole lot back.
- **Sharper Read along, with better punctuation and a dedicated English pack. ✍️** Upgraded the on-device language packs for cleaner punctuation and capitalization, added a dedicated 36 MB English pack with ~25% fewer mistakes, and let existing packs update in place without losing offline access.
- **Character and place names spelled right.** Read along now uses your book’s title, authors, chapters and blurb—plus an optional, cached lookup for cast and place names—so uncommon names come out right. Choose Off, On device, or Online in Settings > Read along > Book names & spelling.
- **Re-transcribe a chapter or a whole book.** Open the Text (Aa) menu in Read along > Transcribe to redo the current chapter from where you are, or transcribe every missing chapter of a downloaded book in the background, playhead first.

## 0.6.3

- **Keep a reading log. 📚** Connect Hardcover, Literal or NeoDB in Settings > Reading log, and it follows the book you’re on, how far you are and when you finish. It’s off until you connect.
- **Leave any book out.** Switch a book off in Your books, or choose Don’t log this book in its menu, and no tracker hears of it.
- **Goodreads and StoryGraph.** They don’t let apps update them, so save a list of your books and import it on their websites. Goodreads can miss a book or pick the wrong one, so look over your shelves afterwards.
- **Choose what next and previous do. 🎧** Skip 30 seconds or change chapter from your headphones and keyboard. Pick one in Settings > Playback.

## 0.6.2

- **Happy New Year! 🎉📚✨** Thank you for listening with Unabridged. Here’s what’s new.
- **Read along in 73 languages. 🌍** Arabic, Greek, Malayalam, Vietnamese, Persian, Hindi and Bengali are some of the new ones. Each word lights up as it’s spoken, and most languages need a small download of 30 to 40 MB.
- **Add languages in Settings.** Open Settings > Read along > Languages to add or remove one.
- **Zoom the whole app. 🔍** Press Ctrl and + or − (⌘ on a Mac), or use the buttons in Settings > Appearance > Interface size. Your size is remembered.
- **Returned books leave your library.** Books you’ve returned to Audible no longer show up and fail to play.

## 0.6.1

- **Podcast episodes on desktop and Android.** Opening a podcast from Audible or Audiobookshelf now lists its episodes, newest or oldest first (with episode search on desktop). Stream or download any episode, and each one keeps its own place and finished mark.
- **Continue listening for podcasts across devices.** In-progress podcast episodes sync to Home and Continue listening across desktop and Android, show your latest episode per show without duplicates, load straight away on launch, and open the podcast’s episodes page when clicked.
- **Add free and Plus titles straight to your library.** Free and Audible Plus podcasts and audiobooks in Explore now offer **Add to library** directly instead of sending you to Amazon.
- **Replies to your feedback, on desktop and Android.** What you send now stays in Settings, under Your feedback, marked Sent, Replied or Done. A dot shows when the developer has answered, and you can write back from there. No account or email needed.

## 0.6.0

- **Audiobookshelf support.** Connect your self-hosted Audiobookshelf server (HTTPS, Tailscale or home Wi-Fi) to browse, stream and download your library, sync your place, finished marks and bookmarks across devices, and listen offline. Works with or without an Audible account.
- **Switch between libraries.** View **All books** together with source badges, or focus on **Audible**, **Audiobookshelf**, or **Your files** from the sidebar switcher. Your choice is remembered, and Audible's Explore store hides when you aren't using Audible.
- **Read along for Audiobookshelf.** On-device transcription now works for both streamed and downloaded Audiobookshelf books, including multi-file MP3 and large M4B books.
- **Fast Audiobookshelf streaming.** Fast 128 KiB opens, 256 KiB single-flight cached range blocks, background read-ahead, pre-warmed multi-file track transitions, and 4× parallel Read Along prefetching.
- **Simplified What's new & GPL-3.0 license.** Cleaner What's new dialog with a quiet coffee link, and Unabridged is now licensed under GPL-3.0.

## 0.5.3

- **Unabridged is now on Android.** Listen on your phone with cover-tinted cards, on-device read along, offline downloads and two-way sync. Get it at [unabridged.cc](https://unabridged.cc).
- **Listening counts toward your Audible stats.** Daily listening time, streaks and listening history now update on Audible as you play.
- **More reliable Audible catalog & sync.** Fixed catalog pagination, Plus ("Included") detection across all Audible stores, and two-way progress and finished sync edge cases.
- **Connecting Discord survives a dropped connection.** It keeps trying for a minute after you approve, and says plainly when it can’t get through.

## 0.5.2

- **Big libraries are more than 2x faster.** Scrolling stays smooth in the list and the grid, however many books you have.
- **Less than half the memory in a big library.**
- **Faster with your own audiobook files.** Fixed the app slowing down when you've added a lot of them.
- **Mark any book as finished.** Fixed issues with marking books as finished, online and offline.
- **Listen to a finished book again.** Play now starts it from the beginning.
- **The player bar stands out in dark mode.** Its shadow now falls over the covers behind it.

## 0.5.1

- **See your library as covers.** Switch any list of your books between a list and a grid from the new View button beside search. Drag the slider to make the covers as small or as large as you like, and the reset button brings back the usual size.
- **Find new releases you'll like.** New releases has its own page: open Explore and choose See all. See what's popular from the last four weeks or the newest first, pick a genre and language, and spot the books you already own. Everything there is out now, with no pre-orders in the way.
- **More to discover in Explore.** See books Audible picked for you and why, along with the most popular books and bestsellers. What you see depends on your Audible store.
- **Sort and filter your books.** Order them by recently added, recently listened, title, author or length. In All books, show just the ones you haven't finished, the ones you have, or your podcasts.
- **A tidier list.** Each book now fits on one neat row with its narrator and the time you have left, so you can see more of your library at once.
- **Pick up where you were browsing.** Open a book from a long list, go back, and you're in the same spot.
- **Sliders are easier to drag.** Grab any part of the round handle, and it keeps following your pointer when it drifts off the line, in the player too.
- **The play button on covers is easy to see in light mode.** Its arrow was white on white.
- **Search fits in small windows.** It gets narrower when there's less room, so it no longer slides under the window's buttons on Windows and Linux.

## 0.5.0

- **Show what you're listening to on Discord.** Put your book, chapter and live progress on your Discord profile. Connect your account and it shows on the web, phone and desktop, or just keep Discord open on the same computer. Choose what appears, and hide any book you'd rather keep to yourself from its right-click menu. It's off until you turn it on in Settings.
- **Read along in a font you love.** Pick from six reading fonts, including Atkinson Hyperlegible Next and Lexend, which are made to be easier to read. Or use any font on your computer, or add one from Google Fonts, a link or a file. Press ⌘⇧F (Ctrl+Shift+F) to search them all, with a live preview as you go.
- **Bigger read along text.** Three new sizes, up to 2.3×, for reading from further away.
- **Read along options, one right-click away.** Right-click the lines to change the text size, font and how they look, without leaving the page.
- **Find any setting quickly.** Settings are now in six sections with a bar to jump between them, and ⌘F (Ctrl+F) searches them all.
- **A calmer dark mode.** Softer greys, quieter buttons and a darker sidebar let your covers stand out. Menus, windows and cards are easier to tell apart.
- **Use the whole app from the keyboard or with a screen reader.** Buttons, books, sliders and menus now have proper names for VoiceOver and other screen readers, and a clear ring shows where you are. Move with Tab and the arrow keys, press Return or Space to choose, and open a book's menu with Control+Return or Shift+F10.
- **Linux: skipping twice quickly goes where you asked.** The second skip could get lost, leaving you at the first one.

## 0.4.1

- **Listen to your own audiobook files on Windows and Linux.** Drop files or a folder anywhere in the window, or choose them in On this PC (Ctrl+O). MP3, M4B, M4A, AAC, WAV, FLAC and AIFF work, chapters come from the files, a Libby download or a cue sheet, and a book split into many files plays as one without gaps. Your files stay where they are.
- **Use the app without an Audible account on Windows and Linux.** Choose Use my own files on the first screen. You can connect Audible later in Settings, and your books, places and bookmarks stay.
- **Quitting keeps your exact place** in your own books. It could be up to 30 seconds behind before.
- **No more repeated sync errors.** Losing the connection while you listen no longer shows an error every 30 seconds. Your place is kept on your computer and sent to Audible when you're back online. If Audible does turn a place down, the app says so once.
- **Listening on your phone and computer stays in step.** Resuming a paused book moves on to where you got to on another device. If you've listened on both since they last agreed, the app asks whether to go to the other place or stay here, and never overwrites the other place without asking.
- **Windows: the end of a book is noticed.** The app mistook the moment after pressing Play for the book stopping, so it could miss the real end and not mark the book finished.
- **Podcast episodes keep their place on Audible.** Saving it failed every time before, and their chapters didn't load.
- **Downloaded books open offline** even if you've never played them on that computer.
- **Portrait covers fit.** Your own books with a tall cover in the file no longer spill out of their square.

## 0.4.0

- **Listen to your own audiobook files (Mac).** Drop files or a folder anywhere in the window, or choose File > Add Audiobooks… (⌘O). MP3, M4B, M4A, AAC, WAV, FLAC and AIFF work, and chapters come from the files, a Libby download or a cue sheet. Your files stay where they are and play from there. After adding, the app shows what it found and asks only what it can't tell, such as whether several files are one book.
- **Use the app without an Audible account (Mac).** Choose Use my own files on the first screen. You can connect Audible later in Settings, and your books, places and bookmarks stay.
- **On this Mac holds both.** Your files and Downloads are listed there, and your own books carry a small folder on their covers in Library.
- **Covers load faster.** Covers appear sooner and fade in smoothly, and the placeholders shown while books load now match the page that's coming.
- **Send feedback from What's new.** The What's new window has a Send Feedback… button, so you can say what you think of an update right after reading about it.
- **No more empty shelf on Home.** With only one book in progress, Home no longer shows a Still listening heading with nothing under it.

## 0.3.9

- **Send feedback from Settings.** About has Send Feedback…, which opens a short form: your message, an email if you'd like a reply, and the app details (version, system and speed, shown before you send). It goes privately to the developer. You don't need a GitHub account, and nothing you send is made public.
- **Now Playing follows the chapter.** The menu bar, Control Center, the Windows media flyout and Linux media controls now show the chapter playing, with the book under it, and their progress bar covers that chapter. Times count at your playback speed, so the time left matches the app's.
- **Books open on their chapter.** A book you've played before opens straight on the chapter's progress bar, instead of showing the whole book for a few seconds first.

## 0.3.8

- **Read along can follow word by word.** Choose Word by word in read along's Aa menu, or turn on Read along word by word in Settings. Long sentences are broken into short lines, in bigger type in Now Playing, and in the mini player too. A soft gradient made from the background colour moves through the words as they're spoken. What you've heard of the sentence stays lit, and the rest waits faintly. The list stays still while a sentence is read, then glides to the next one.
- **Look around while you listen.** Scroll read along by hand and it stays where you put it for a few seconds, then returns to the line being read.
- **What's new after an update.** The first time you open the app after an update, What's new in the sidebar lists what changed, including any versions you skipped. It works offline and is always in Settings, under About.
- **Support Unabridged from Settings.** About now has Buy me a coffee and Sponsor buttons next to Star on GitHub, the same links as the website.

## 0.3.7

- **Sharper numbers.** The percentages on the In progress page and the value in the speed picker now use the regular interface font instead of the pixel font, so they no longer look blocky.
- **Finished books sync with Audible.** Books you mark as finished in the Audible app or on the website now show as finished here, under Finished and with a Finished label in your library. A book page has Mark as finished and Mark as unfinished, and the change reaches Audible too. If you're offline it's sent the next time the library refreshes.
- **Windows: buffering isn't stopping.** While a streamed book waits for data, the app now shows Loading… and still knows it's playing. Before, it treated the wait as a stop, so reaching the end of the book later wasn't noticed.
- **Right-click a book** in your library, on Home or in In progress for Play, Details, Mark as finished, Download or Show in Finder, and Companion PDF. Library rows also have a check button to mark a book finished.
- **Finishing a book marks it finished.** When playback reaches the end of the last chapter, the book is marked finished here and on Audible, and Now Playing turns into a book-complete screen with books to go on to from your library. On another page, a popup in the corner leads to it.

## 0.3.6

- **Companion PDFs.** Books that come with a PDF of maps, charts, notes or course material have a Companion PDF button on the book page and a PDF icon in Now playing, so you can open it while you listen. It downloads once and opens in a full-page reader with the player still at the bottom.
- **A reader that feels like a PDF viewer.** Pages fit the window and scroll in one column. Zoom with a pinch, ⌘+ and ⌘− (⌘0 fits the page again), ⌘ and scroll, or the − and + in the header. Pages are redrawn sharper when you zoom in. The arrow keys, Page Up, Page Down, Home and End scroll, the header shows the page you're on, and each book remembers its page and zoom.
- **Select and copy text from the PDF** on macOS: drag to select, double-click a word, triple-click a line, or ⌘A for everything, then ⌘C.
- **Open the PDF elsewhere.** Open in Preview (Open in PDF viewer on Windows and Linux) hands the file to your usual app. On Linux, pages are drawn with `pdftoppm` from poppler-utils; without it the reader says so and opens the PDF in your default viewer instead.
- **Time left follows your speed.** At 2×, a 4-hour book now shows about 2 hours left. The sleep timer's end-of-chapter wait and the Almost done tag count time the same way.

## 0.3.5

- **Read along without spoilers.** Lines ahead of the narrator can be shown, faded, blurred, dotted, covered with blocks or hidden, and each one is revealed as it's read. The line being read can sit at the top, middle or bottom of the view.
- **One Aa menu for read along.** Text size, where the current line sits and how lines ahead look are all in the Aa button under the transcript.
- **Choose the speech engine.** Settings, Speech recognition picks Automatic, Apple or a Whisper model. A Whisper model that isn't downloaded yet asks before downloading.
- **Keyboard shortcuts.** Space plays and pauses, and the left and right arrows skip back and forward 30 seconds.
- **Close the transcript search.** The search bar has a close button, and ⌘F (Ctrl+F) opens and closes it.

## 0.3.4

- **What's playing shows up in your system's media controls.** The book, its cover and your place in it appear in Control Center and the Now Playing widget on macOS, in Windows' media controls with play, pause and skip buttons on the taskbar preview, and in the media controls of Linux desktops.
- **Your book in the Dock.** Turn on Settings, Show the book in the Dock, and while a book is loaded the Dock icon becomes its cover with a bar for the chapter's progress. It changes smoothly from the app icon and back, and the bar moves as you listen.

## 0.3.3

- **Unabridged for Windows and Linux.** Install with one line in a terminal (see the README), or with the Windows setup or Linux download below. Both update themselves: when a new version is ready, "Update ready" appears in the sidebar.
- **Read along is much faster on Windows.** The speech engine was being built without compiler optimizations; text now appears within a couple of seconds on a GPU.
- **Switching speech models is instant.** Fast and Most accurate both stay downloaded, so switching back doesn't download again, and a first download shows its progress. Fast is marked Recommended on Windows and Linux.
- **Read along keeps its work.** Every line is saved as it's transcribed, so leaving a chapter halfway and coming back carries on instead of starting over.

## 0.3.2

- **Chapters, parts and sections.** The chapter list shows a book's structure: parts as headings, and sections folded under their chapter, opened with a chevron. The chapter playing opens by itself. "Chapter 3 of 16" counts real chapters, not every section.
- **The progress bar shows a chapter's sections.** The bar covers the whole chapter and splits into its sections; hover one to see its name.
- **Sleep after several chapters.** The end-of-chapter sleep timer has − and + to stop after 2, 3 or more chapters.
- **Continue listening is in order.** Books in progress are ordered by when you last listened, not when you bought them.
- **The player keeps its chapter** in books whose chapters have sections.

## 0.3.1

- **Voices sound natural at faster speeds.** Above 1× narration could warble or stutter. It now stays clear at every speed, for streamed and downloaded books.

## 0.3.0

- **Read along on macOS 14 and 15.** Macs without Apple's speech recognition (it needs macOS 26) now read along too, with an open Whisper model that runs on your Mac. The first time, choose **Most accurate** (575 MB) or **Smaller** (265 MB) and it downloads once.
- **Sponsor.** If you enjoy Unabridged, you can now support it on [GitHub Sponsors](https://github.com/sponsors/hk-vk).

## 0.2.0

- **Stream any book.** Play starts a book straight away without downloading it first. Downloading is now optional: a small download icon next to Play saves the book for offline listening. Recently streamed parts are cached, so going back over a stretch doesn't fetch it again.
- **The player opens at once.** Pressing Play takes you straight to Now Playing, which loads the book there. Skips pressed while it loads count from where you left off.
- **Read along on streamed books.** Read along fetches the chapter you're in, then transcribes it as before. The first lines appear within seconds, and it stops working on a chapter you've moved away from.
- **Search the transcript.** The search button next to the chapter name (or ⌘F) finds a word in the chapter, or a chapter by name; pick a match to jump there.
- **Read along keeps up on slow connections.** Chapters are fetched in small pieces, several at once, and the next two chapters are made ready while you listen.
- **Recovers from a dropped connection.** A stream that stalls reconnects by itself, and Play on a book that failed to load tries again from where it got to.
- **Sign-in no longer gets stuck.** If the app doesn't move on after you sign in with Amazon, "Not continuing? Paste the address yourself" shows what Amazon's error page looks like and where to copy its address, with a box to paste it into.
- **Progress shows where you are.** Percent and time left follow your place on this Mac, not Audible's last saved figure, which could lag far behind.

## 0.1.0

The first public release: a native Mac app for your Audible library.

- **Your whole library, natively.** Library, In progress, On this Mac, Bookmarks, Authors, Series and Finished, with search across titles, authors and narrators.
- **Progress you can see at a glance.** Progress bars on covers, a chapter bar for the book you're playing, and "Almost done" when a book is nearly finished.
- **A player built around chapters.** Each book's player takes its colour from the cover. Skip 30 seconds, change speed from 0.75× to 2.5×, set a sleep timer for minutes or the end of the chapter, and add bookmarks.
- **Read along.** An on-device transcript follows the narration; click a line to jump there, and change the text size with ⌘+ and ⌘−. Needs macOS 26.
- **Mini player.** A small floating window that stays above your other apps.
- **Pick up where you left off.** Your position syncs with Audible, so you can move between your Mac and your phone.
- **Offline listening.** Download books to your Mac and play them without a connection.
- **Explore.** Browse Audible's catalog and new releases.
- **Looks right on your Mac.** Light, dark or automatic, five accent colours, and a light or dark app icon.
- **Automatic updates.** Checks once a day; Settings → About has Check for Updates….
