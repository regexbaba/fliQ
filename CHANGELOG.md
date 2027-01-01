# Changelog

Project changes to fliQ are documented here using [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Convert Word documents (DOCX) to Markdown from the right-click menu or with `fliq convert report.docx --to md`. Headings, lists, tables, links, footnotes and formulas are kept. Pictures go unchanged into a `-media` folder beside the new file. This uses [Pandoc](https://pandoc.org/installing.html), like the conversions from Markdown. Pictures that a document only links to on the web stay links and are never downloaded.
- Tests cover the folder names and links of the Markdown, cleaning up after a failed save, and, with a real Pandoc, pictures, tables, long paths and linked pictures that must not be loaded.
- Added a roadmap to the fliQ website in English and Turkish: what is being worked on now, what comes next and which ideas are open, with a link to suggest a feature. It has its own address (`/en/roadmap`) and is part of `llms.txt`. Added tests.
- Added a toggleable New Year's winter theme to the fliQ website: a standalone vector Santa hat perched on public fliQ logos with hover tilt and zero layout shift, a full-viewport Canvas 2D multi-layer snowfall overlay controlled by a frameless snowflake icon toggle with `localStorage` persistence and `prefers-reduced-motion` support, and heading snowdrifts measured via `Range.getClientRects()` with cursor and touch brush clearing plus unit tests.

## [0.3.0] - 2026-12-29

This Windows x64 release brings everything from the 0.3.0 betas to the stable version: pictures, video, audio, PDFs, tables and documents, the Resize window and profiles. Upgrading from an earlier version keeps your settings, profiles and operation history.

Run the installer or extract the portable ZIP. This build is unsigned, so SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- Choose the order of the files before they become one PDF. Select several pictures or PDFs, open **Custom…** and go to **Combine**. Every file shows a small picture and its number of pages. Drag a row or use its arrows. **Combine into PDF** and **Merge PDFs** in the menu still start at once, sorted by name.
- `fliq combine-pdf --keep-order` uses the files in the order you list them.
- **JPEG background** in Settings fills the transparent areas of pictures saved as JPEG. White stays the default. `fliq convert --background "#203040"` sets it for one job.
- Your own image profiles can have a file size limit, such as 500 KB. fliQ starts with the quality of the profile, then lowers the quality and finally the dimensions. The notification shows the size before and after.
- BMP and TIFF files have **Custom…** in the menu.

### Changed

- Compressing a video in Performance mode on an NVIDIA graphics card also decodes it there. Five test videos from 720p to 4K took 23 to 38% of the previous time on an RTX 4060, and the files had the same size and quality. Videos that the card cannot decode are compressed as before.
- Fitting a photo into a file size takes 12 to 50% less time. fliQ tries the quality on small parts of the picture first.
- Saving the pages of a PDF as pictures takes about 40% less time, and so does compressing a scanned PDF. Pages and pictures are saved on several processor cores at once.
- Large photos need less memory: about 30% less when compressing a JPEG and 10 to 25% less when converting or resizing. Turning a CSV file into an XLSX workbook needs about a third of the memory. The pictures and tables stay the same.
- Jobs from the Windows 11 menu and the **Custom…** window start without the wait for more files, since both send the whole selection at once.
- Stable releases no longer need a signature. Until fliQ has a certificate, every release is unsigned.
- `fliq.exe` and the setup carry complete version details, and so do `fliqw.exe`, `fliq-settings.exe` and `fliq_shell.dll`.
- The README and the website show that fliQ is listed on [Rustyard](https://rustyard.store/apps/fliq/).
- Tests cover the order of the files in the window and in the finished PDF, background colors, transparent pictures, profile limits, pictures that are freed in parts while they are saved, large pictures resized in parts, the attempts of a video compression and the start without a command.

### Fixed

- `fliq.exe` and `fliqw.exe` end with code 0 when they start without a command. Before, they ended with 2, which WinGet reported as an error after installing.
- When a picture does not fit its size limit, the command line says how to go on.
- A transparent PNG that already has the shape of a social media size gets the chosen fill behind it. Before, its transparent areas could turn black or show a hidden color.
- **Image color** in the Resize window also fills a transparent PNG that becomes a JPEG to stay below the size limit.
- Cancelling the compression of a PDF with thousands of parts stops right away.

## [0.3.0-beta.9] - 2026-12-27

This Windows x64 beta adds a background in the picture's own color to the Resize window. Upgrading from an earlier version keeps your settings, profiles and operation history.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- **Image color** in the Resize window uses the general color of the picture as its background. The preview shows it, and with several files every picture gets its own. On the command line, this is `--shape own-color`.

### Changed

- Tests cover the general color of a picture and the new button in both languages. The installer test also upgrades from 0.3.0-beta.8.

## [0.3.0-beta.8] - 2026-12-27

This Windows x64 beta adds a window to resize pictures. Right-click a picture, type its new size and see the result before you start. It also fixes a hang when several pictures are processed at once. Upgrading from an earlier version keeps your settings, profiles and operation history.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- **Resize…** in the Explorer menu of JPEG, PNG, WebP, HEIC and AVIF files opens a window for the size of this one job. Type a width or a height and the other side follows, or choose a percentage up to 400%. Without **Keep proportions**, both sides are free, and a picture of another shape is cropped, stretched, or shown whole on a color or on a transparent background.
- The same window can save the resized picture as JPEG, PNG or WebP and keep it below a file size limit. The preview shows the new shape, and the size in pixels and the file size before and after. fliQ works the file size out by making the picture in memory.
- `fliq resize --exact` takes a size such as `1200x800`, `1200x`, `x800` or `150%`, together with `--shape`, `--to` and `--limit`.

### Changed

- **Size in pixels** in the Custom window is now **Resize** and has the options above. The quick **Resize** entry with the size from Settings stays in the menu.
- When custom profiles fill the 16 entries that the classic menu can show, the entries that the window also offers make room for them: Fit file size, the quick Resize, then Extract text.
- Tests cover the new sizes, shapes, formats and limits, the preview of the result, the menu entry in both Explorer menus, the window in Edge in both languages, and files that wait for memory. The installer test also upgrades from 0.3.0-beta.7.
- The README describes the current features by task and shows the Resize window.

### Fixed

- Working on several pictures at once could hang forever, from the Explorer menu and from the command line. A thread that was working on one picture could pick up another one that waited for the first to finish.

## [0.3.0-beta.7] - 2026-12-26

This Windows x64 beta adds a window for the options of a single job. It makes pictures and videos ready for social media, shrinks PDFs and protects them with a password, reads the text of scans, and opens AVIF pictures. Upgrading from an earlier version keeps your settings, profiles and operation history.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- The Explorer menu has a new **Custom…** entry for pictures, videos and PDFs. Its window asks for the options of one job, such as size, file size limit, PDF pages or a password, and leaves the saved settings alone.
- Pictures and videos can be turned into 9:16, 2:3, 3:4, 4:5, 1:1, 4:3, 3:2 and 16:9 in the size that social media platforms publish. Each format has an icon that shows its shape. What does not fit is cropped, or shown whole in front of a blurred copy, white or black.
- The window has ready file size limits for WhatsApp, Discord and mail.
- AVIF pictures open without a codec from the Microsoft Store and convert to JPEG, PNG, WebP and PDF.
- **Compress PDF** makes PDFs with photos smaller. Text stays sharp, and a copy is kept only if it saves space.
- PDFs can be protected with a password, and a password that you know can be removed. The password is never written to the settings, the history or the log.
- **Extract text** saves the text of pictures, scans and PDFs as a text file. Windows reads it on this computer; nothing is uploaded.
- WAV, FLAC, OGG and MP3 files convert to M4A.

### Changed

- Resizing, icons, file size fitting and phone photos that lie on their side are faster: on a test PC shrinking a 24-megapixel photo took 247 ms instead of 457, an icon 246 ms instead of 694, fitting a 12-megapixel photo into 500 KB 833 ms instead of 1405, and turning a 24-megapixel photo upright 347 ms instead of 950.
- The README is shorter and starts with what fliQ does. The details of every action and setting moved to the new `docs/guide.md`.
- Automated tests also cover the new window in Edge, and the upgrade from 0.3.0-beta.6.

### Fixed

- Compressing a Full HD video in High quality no longer stops with FQ-509 when an FFmpeg from another source is used.

## [0.3.0-beta.6] - 2026-12-24

This Windows x64 beta brings back files that a shutdown interrupted, lets you hide the menu actions you never use, and moves undone files to the Recycle Bin. Upgrading from an earlier version keeps your settings, profiles and operation history.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- Settings → Right-click menu lists every action, such as Resize, Remove location & metadata, Combine into PDF and the image profiles. Uncheck the ones you never use, and they leave the menu of every file type. All of them stay on until you change something, and the commands keep working.
- Files that were running or waiting when fliQ was closed, or when Windows shut down, are no longer lost. The Operation center lists them as interrupted, and one click runs them again.
- The first video, audio or PDF conversion from the menu shows the progress of its one-time tool download, with a button to cancel it.
- A new security policy, `SECURITY.md`, explains how to report a vulnerability in private.

### Changed

- Screenshots, logos and charts converted to WebP are saved without any quality loss when that makes the smaller file, which it usually does. Text stays sharp. Photos are converted as before.
- An SVG that links to a picture outside the file is refused with the new code FQ-308. Before, the result silently lacked that picture.
- Undo moves the created file to the Recycle Bin instead of leaving a `.fliq-undo` file in the folder. Only drives without a Recycle Bin, such as network drives, still use that name.
- New installations start in Turkish when Windows is in Turkish. Existing settings stay as they are.
- Files made with your own image profile carry its name, such as `photo-Blog-cover.webp`, instead of a random ID.
- Every push now builds the installer and tests a new installation, upgrades from 0.0.1-preview, 0.1.0 and 0.3.0-beta.5, and removal. Before, this ran only during a release and covered only the first preview.

### Fixed

- Spreadsheets saved as CSV quote every text that contains a comma, semicolon or tab, so a column of names such as `Smith, John` stays one column when the file is read again.
- A damaged history file no longer stops fliQ from recording operations. It is kept as `history.damaged.json` and a new history starts.
- Undo leaves the result in place when the history cannot be saved, for example on a full disk.
- Retrying failed files keeps the ones that cannot run now, such as those of a deleted image profile, in the list.
- Files you cancel are counted as cancelled instead of failed, in the notification and in the Operation center.
- Notifications work right after installation. Windows reports no notification setting for an app before its first notification, which fliQ took for turned off, so neither results nor the question before a tool download appeared.

## [0.3.0-beta.5] - 2026-12-24

This Windows x64 beta turns a single picture into a PDF from the menu, does more with HEIC photos, and shows how much smaller a file became. It keeps every page of scanned TIFF files, keeps photos upright when their metadata is removed, and works with CSV files the way Excel does in your region.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

### Added

- JPEG, PNG, WebP, GIF, BMP, TIFF and HEIC pictures have Convert to PDF in the menu, so a single photo or scan becomes a PDF in one step. Combine into PDF stays for several pictures. With four profiles of your own, the classic menu for WebP leaves the entry out, because Windows shows 16 entries at most.
- HEIC photos can be converted to WebP, resized, fitted to a file size and used with image profiles. Resized and fitted copies are saved as JPEG.
- Notifications for compressed, resized and fitted files show the size before and after, such as "8.4 MB → 1.1 MB". The Operation center shows it for every converted file.
- CSV files with semicolons or tabs, decimal commas such as 12,50 and a "sep=" line become correct Excel tables. Files in the regional encoding of Windows and the Unicode text of Excel are read too. An amount such as 1.250 in a file with semicolons stays text, because it could mean two different numbers.

### Changed

- CSV files made from XLSX follow the region settings of Windows. Where decimals have a comma, as in Türkiye, cells are separated with semicolons and numbers are written as 12,5, so Excel no longer opens every row in one column. A CSV with a single column of such numbers is read as one column there too. Elsewhere, and on Linux and macOS, commas and decimal points stay.
- Every push now tests the Finder menus on Macs with Apple silicon. Intel Macs, which GitHub often had no room for, are tested weekly.

### Fixed

- Settings opens in the middle of the free screen area and becomes lower where the screen is small, so that the Save button no longer hides behind the taskbar. The window can also be made lower than before.
- Settings shows "Getting ready…" while WebView2 starts slowly, as on the first start after installation, instead of an empty window. The colours of the logo pass over the text and turn it blue. The text stays still when animations are off in Windows. Starts under 0.7 seconds stay without the text. With the Windows theme setting, the window has the matching colour from the start.
- TIFF files with several pages keep all of them. PDF gets every page, and other image formats get a folder with one picture per page. Before, only the first page was converted without a warning. Scans also keep their paper size in the PDF.
- Remove location & metadata no longer turns phone photos on their side. Only the orientation stays, without the location or anything else. A kind of PNG text that could keep private notes is now removed as well.
- Excel shows Turkish and other special letters correctly in CSV files made from XLSX. CSV numbers with more digits than Excel can store stay text instead of being rounded.
- Converting a file again with another quality while the first run is still busy is no longer skipped.
- Cancel stops PDF work after the current page, or the current file when merging, instead of at the end. Splitting a PDF writes its pages faster.
- Rotated PNG scans with a different horizontal and vertical resolution get the right page size in PDFs.

## [0.3.0-beta.4] - 2026-12-23

This Windows x64 beta has a new Settings window with five plain views, one Save button, a theme choice and a faster start. It opens converted files in File Explorer, uses an FFmpeg that is already on the computer, keeps the colours of photos and converts several large photos side by side.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Stable release](https://github.com/regexbaba/fliQ/releases/latest)

Issues are public. Remove private paths and personal data before posting.

### Added

- Converting, compressing, resizing or combining a JPEG that ends early, as after an interrupted download, now warns that part of the picture may be missing. The CLI and Windows notifications show it, and the history keeps it. Added tests for thumbnails, trailing data and files cut at different places.
- The Operation center can undo every listed result of a finished selection after one confirmation. A result that changed or is in use stays and is reported.
- The summary notification offers a Details button when files failed, produced a warning or were skipped for different reasons. It opens Settings, where the Operation center lists each reason.
- Selections of up to 20 files that take longer than two seconds now show a progress notification too, for pictures even before the first file is done, unless they are video or audio, which have their own. Every progress notification for a selection has a Cancel button. Files that have not started are then reported as cancelled and can be retried from the Operation center.
- Setup and uninstall follow the Windows display language in English or Turkish. The last page explains where the menu is and offers to open fliQ instead of the README.
- Uninstalling offers to delete the downloaded FFmpeg and PDFium tools. It also removes old notification links and, together with the settings, the browser cache of the Settings window.
- Settings shows the download, verification and unpacking of an optional tool while it installs.
- File names in the Operation center open the folder in File Explorer with the file selected, for the original and for the result. A file that was moved or deleted is reported. Results from earlier versions have no location. Added tests.
- fliQ now looks for FFmpeg on the computer before it asks to download it, including copies from WinGet, Scoop and Chocolatey. It must be version 7 or newer and have every encoder that the menu offers. PDFium runs inside fliQ, so only the exact library that fliQ would download is accepted. Settings shows "Already on this computer". Added tests.
- Settings has a theme choice under General: dark, light or the Windows setting.

### Changed

- Settings is split into Operations, Conversion, Right-click menu, Tools and updates, and General. One Save button, enabled when something changed, replaces the two that had to be used together. It opens on Operations when there is history. The boxes, badges and nested scroll areas are gone. Added tests for navigation, unsaved changes and every save result.
- Size limits in Settings accept KB and MB, such as "1.5 MB" or "1,5 MB".
- PDFs made from JPEG photos keep the original JPEG data. They are written without quality loss and about as large as the photos. Three 12-megapixel photos took 0.2 instead of 1.0 seconds and 12 instead of 73 MB. Location and other metadata are left out, and orientation is kept. HEIC and lossy WebP photos are stored as JPEG at quality 90. Added tests for orientation, metadata, progressive, grayscale and CMYK files.
- Pictures in a PDF now fit an A4 page unless the file states a print resolution. A phone photo previously became a page of more than one square metre.
- Combining pictures now names the result after the first file with "-combined", such as `scan 1-combined.pdf`.
- "Releases" in Settings opens the new version directly when one is known, and turning on automatic checks runs the first one at once.
- Converting an animation to animated PNG decodes it once instead of twice. Added tests.
- Large photos in one selection now convert, compress and resize side by side while their estimated memory fits the RAM budget of the resource profile. Before, every image above 128 MiB of estimated memory ran alone and at most four ran together. Eight 12-megapixel photos took 1.4 instead of 5.0 seconds to convert to WebP on a 6-core computer, with identical output bytes and a higher memory peak (429 instead of 79 MiB). Single files take the same time. Added tests for the budget and the estimates.
- Selections from the Windows 11 menu start at once instead of waiting 0.3 seconds for more files. The classic menu still waits, because Explorer starts it once per file.
- Explorer menu entries that use a saved limit show it, such as "Fit file size (1 MB)" and "Resize (1920 × 1080)".
- Saving in Settings also updates the Explorer menu if this installation registered it, so a new language, format order or limit appears without a second step.
- Summary notifications leave out counts of zero, name the reason when all failures or all skipped files share one, and read "2 failed. The file is empty (FQ-203)" instead of "0 processed, 2 failed (FQ-203)".
- Clicking Install under Optional tools is now the consent for the download. The second confirmation, a Windows notification, made installation impossible with notifications turned off. Explorer and the CLI still ask.
- Settings now says where to find fliQ in the Windows 11 right-click menu, both in the empty Operations list and beside the menu repair button.
- Starting Settings again, for example through **Details** in a notification, shows the window that is already open. Two windows could overwrite each other's changes before. Added tests.
- Conversion settings say which right-click action they apply to, and the JPEG and WebP options stand together. Per-extension reset also restores formats that were switched off, and the bottom bar appears only when there is something to save or report.
- Installing or repairing the menu in Settings uses the saved settings and leaves unsaved changes alone.
- Error help and Settings use the same names for the same things in English and Turkish, and point to Report a problem where the earlier advice ended with "send us the message".
- Settings verifies the optional tools when their section is opened, not on every start. fliQ still verifies them before each use.
- Settings no longer starts PowerShell to check its own signature on every launch. The check runs when an update is available. Installing an update verifies the same signatures as before.
- Settings starts in English and dark on a new installation. A saved language stays. An installation without a theme setting becomes dark.
- Settings uses the DM Sans and Sora fonts, which are included. Their licenses are in the third-party notices.
- Settings opens faster. The window hands the saved settings and the history to the page, has the right background from the start and no longer shows another language or a white area first.
- Prepared the Windows x64 beta.4 installer, portable archive, download links and bilingual release notes. Extended the update tests to cover the step from beta.3.

### Security

- XLSX to CSV now keeps text cells such as `=HYPERLINK(...)` or `+cmd|...` from running as formulas when the CSV is opened in a spreadsheet program. They get a leading apostrophe. Numbers, phone numbers and other text are unchanged. Added tests.

### Fixed

- Photos keep their colours. Every conversion dropped the colour profile, so pictures from an iPhone (Display P3) or a camera set to Adobe RGB looked duller afterwards. JPEG, PNG, WebP, TIFF and photos in a PDF now keep the profile. BMP, ICO, GIF and other pictures in a PDF are converted to sRGB. This also covers compress, resize, fit size and image profiles. Animations are unchanged. Added tests.
- Settings opens the right section, marks and focuses the field when a value cannot be saved. Resize and image size limit have their own messages. Keyboard focus no longer gets lost after an update check, a problem report or a failed retry. Added tests.
- Cancelling a selection also stops files that were waiting for memory. Up to one file per worker could still run. Added a test.
- Scanned CMYK JPEG files keep their print size in a PDF. Added a test.
- A media file that never answers, for example on a disconnected network drive, no longer blocks the queue. Reading its properties stops after 60 seconds.
- The Operation center now lists failed files after the first 100 of a selection, up to 500 failures, so that they can be retried.
- A retry that could not reach the conversion queue no longer uses up the failed files. They can be retried again.
- After a declined or failed FFmpeg download, a later conversion in the same session asks again instead of repeating the old error. One answer still covers every file of a selection, now for PDF tools too.
- The message for a blocked download question points to Optional tools in Settings instead of a terminal.
- The title bar of Settings follows the chosen language instead of always reading "fliQ Settings". Added a check to the live Windows test.
- Error codes in the Operation center show a hand pointer and change colour under the mouse, so that they look clickable.

## [0.3.0-beta.3] - 2026-12-23

This Windows x64 beta keeps animations between GIF, WebP and PNG, gives every failure a code with an explanation on the website, and shows messages and notifications in English or Turkish. Failed files can be retried from the Operation center. Large videos convert faster on supported NVIDIA cards.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Stable release](https://github.com/regexbaba/fliQ/releases/latest)

Issues are public. Remove private paths and personal data before posting.

### Added

- The Operation center can retry only the failed files of a finished batch with the current settings. Files that succeeded are left alone, each failure can be retried once from its batch, and PDF groups run again as a whole. Added tests for claiming files, changed settings, deleted profiles, unknown operations, older history and the Settings button.
- Settings on Windows can open a prefilled GitHub bug report. It shows the fliQ and Windows versions before opening the form and adds no file names, paths or logs. Added tests for URL encoding, form field names, the live values, translations and browser launch failures.
- Documented the code signing policy, release roles and network use in the README.
- Added a benchmark script that compares two builds on images. It alternates runs, reads CPU time and peak memory from the operating system and checks that output bytes match.
- Converting between GIF, WebP and PNG now keeps the animation, with its frame timing, repeat count and transparency. GIF output is limited to 256 colours per frame. Added tests for every direction, lossy and lossless WebP, transparency, repeats and frames with many colours.
- Converting an animated image to JPEG, BMP, TIFF, ICO or PDF now warns that only the first frame was kept. The same happens when a later frame is damaged. Animated WebP and PNG files previously lost their frames without any message. The CLI, Windows notifications and the Operation center report it in single conversions, batches and combined PDFs. Added tests for frame detection, truncated and damaged files, each warning, older operation history and actions that keep or refuse animations.
- Every failure now has a code, such as FQ-103 for a file that another program keeps open. The CLI and log show it with the message, Windows notifications show it when all failures share one cause, and the Operation center opens its explanation on the website. The 63 codes separate missing, locked, protected and empty files, damaged input, unsupported choices, missing tools and full drives. Causes and fixes are listed in English and Turkish in `assets/errors.json`. Added tests for the codes, the list, links, notifications and older operation history.
- Windows notifications, their buttons, CLI messages and the reasons in the Operation center now follow the language setting in English or Turkish. The Operation center keeps both languages, so earlier results switch with Settings. The log stays in English. Missing, locked and similar files show one clear sentence instead of the Windows text. An error that stops a whole command now has its code and a link too. Added tests for both languages in messages, notifications, the CLI, saved history and Settings.

### Changed

- Combining images and merging PDFs from Explorer now order numbers in file names by value, so page 2 comes before page 10. Added tests for leading zeros, mixed case, long numbers and equal names in different folders.
- The Settings window works better with a keyboard and a screen reader. Focus stays in place after a list is rebuilt, settings are saved or an operation is undone. The extension list is one Tab stop with arrow keys, and rows, buttons and tools announce what they belong to.
- Clearer Turkish texts in Settings. **Menüyü güncelle** replaces a label that read like saving again, and the undo confirmation now says **Geri al**.
- Prepared the Windows x64 beta.3 installer, portable archive, download links and bilingual release notes. Extended the update tests to cover the step from beta.2.
- Large H.264, HEVC, VP9 and AV1 videos now stay on the NVIDIA GPU from decoding to H.264 encoding. On a GeForce RTX 4060, 12-second 4K clips converted in about half the time with over 80% less CPU time and identical video and audio packets. Rotated, cropped, interlaced, 10-bit, odd-sized and oversized videos keep the software decoder, and every earlier fallback remains. Added tests for input selection, hidden frame edges, encoder settings and fallback order.
- Lossy WebP export no longer makes a full-size ARGB copy of the image. Peak memory for a 24-megapixel photo fell from 222 to 112 MiB with byte-identical files. Added parity tests for sizes, transparency and quality levels, and for unsupported dimensions.
- Moved the macOS menu tests to their own workflow so hosted Mac shortages no longer mark the Windows and Linux CI as failed. Pushes use an Intel runner. A weekly or manual run also covers Apple silicon.
- Updated the checkout action to its Node.js 24 release.
- Browser links opened from Settings now accept only fliQ project pages with safe characters and report a failed launch. Added tests for both.

### Fixed

- Text on highlighted buttons and the selected extension was invisible in Windows high contrast. Slider tracks, slider focus and progress bars were missing there too. Added a browser test for keyboard focus, high contrast and a window at 200% zoom.
- Settings could not be used at 200% zoom in a small window, and long messages in the footer were cut off.
- Animated PNG delays such as 1/60 second no longer lose their fraction, so the converted animation keeps its length. Delays above 65 seconds keep hundredths in animated PNG, and a delay above the GIF maximum no longer slows down the next frame. Added timing tests.
- A full disk during a video conversion stops at once and is reported as such, instead of trying every other encoder first.
- Compressing a video file without a picture reports FQ-503 instead of FQ-202.
- A running Explorer worker follows a changed language, notification or adaptive ordering setting from the next batch. Extended the worker test to cover it.
- The Settings executable now names fliQ contributors as its publisher in Windows file properties. Packaging checks the value.

## [0.3.0-beta.2] - 2026-12-22

This Windows x64 beta improves PDF grouping in classic Explorer, reduces memory use during RGB8 BMP and TIFF export, and keeps progress visible while long conversions run.

Install manually or extract the portable ZIP. This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it. On Windows 11, press Shift+F10 for the classic menu.

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Stable release](https://github.com/regexbaba/fliQ/releases/latest)

Issues are public. Remove private paths and personal data before posting.

### Changed

- Prepared the Windows x64 beta.2 installer, portable archive, download links and bilingual release notes. Updated the version example in the feedback form.
- Accelerated RGB8 BMP export with in-place channel swaps and row writes. Added a photo benchmark and tests for byte parity, row padding, dimensions and short writes.
- Kept RGB8 pixels in their original layout when writing BMP and TIFF. Small JPEG and PNG inputs can share worker slots for these targets. Added pixel, transparency and mixed-batch recovery tests.
- The Windows Operation center now renders file rows only for expanded batches and reuses pending history requests when Settings becomes visible again. Added browser tests for 2,000 file entries, fresh details on expansion and overlapping visibility events.

### Fixed

- Classic Explorer now groups individual PDF combine and merge requests by folder and action for one second after the last new file. Explicit multi-file selections stay separate. Added timing tests for delayed arrivals, busy workers and unrelated conversions.
- Kept the FFmpeg memory limit error visible when no fallback encoder succeeds during conversion or compression. Tested that a memory stop removes partial output and allows a subsequent write.
- Saved partial Explorer progress on a 250 ms timer so a slow conversion no longer hides earlier results. Completed batches still save immediately. Restored the 20-batch history limit as concurrent work finishes without dropping running batches. Added regression tests for both cases.

### Added

- Tested beta.1 to beta.2 update selection, stable-channel isolation and downgrade prevention.

## [0.3.0-beta.1] - 2026-12-22

Try the first public Windows x64 beta on a copy of a file. Install manually or extract the portable ZIP. The installer registers the classic Explorer menu (Shift+F10 on Windows 11). This build is unsigned. SmartScreen may warn about the publisher. Check the download against SHA256SUMS.txt before running it.

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Request a feature](https://github.com/regexbaba/fliQ/issues/new?template=feature_request.yml) · [Stable release](https://github.com/regexbaba/fliQ/releases/latest)

Issues are public. Remove private paths and personal data. English and Turkish are welcome.

### Changed

- Allowed up to five decoder threads for large MPEG-4 Part 2 sources on the fast NVIDIA H.264 conversion path. Kept the Eco, CPU, RAM and user limits, the four-surface queue and the existing quality settings. Added thread-budget tests and updated the Windows performance notes.

### Fixed

- Kept format badges in ASCII when switching to Turkish and made extension search accept dotted and dotless I. Added language-switching and theme regression tests.
- Included usage counts when users choose to remove settings on Windows. Added a separate opt-in prompt for deleting operation history and undo records. Silent uninstall retains these files. Extended installer checks and documented the choices.
- Skipped unsupported OpenH264 encoding above 9,437,184 pixels per frame in video conversion and compression. Added a resolution-specific error, boundary tests and documentation. Hardware encoders and stream copy remain available.

### Added

- Opened the Windows x64 public beta with English and Turkish website guidance and GitHub forms for beta feedback, bug reports and feature requests.
- Updated packaging for beta tags and tested upgrades from preview builds. Unsigned betas require manual installation. Stable releases still require production signing.
- Tested classic Windows menu registration, translated upgrades, stale command removal and uninstall ownership in a private registry hive. Verified installation, upgrade and silent removal with isolated Inno Setup packages.
- Added a Windows portable conversion test covering every catalog target and alias with temporary inputs, output validation and original-file checks.

## [0.2.0-preview.3] - 2026-12-21

This Windows x64 preview adds resource profiles, an operation history with undo, optional tool management and update checks. Verify the download against `SHA256SUMS.txt` before running it. Unsigned builds use manual updates through GitHub.

### Added

- Added a bilingual website changelog with version links, language switching, sitemap entries and tests for synchronization with the project changelog.

- Added Eco, Balanced (default) and Performance profiles in English and Turkish Settings, with configuration validation, saved drafts and Windows WebView2 persistence tests.
- Added a Python benchmark for elapsed time, sampled process-tree memory, CPU time, I/O and FFmpeg concurrency on temporary input copies.

- Added Windows update checks in English and Turkish. Users can check GitHub manually or opt into a daily check when Settings opens. Stable builds exclude prereleases and preview builds compare both channels using SemVer.
- Added a confirmed setup launch for signed installations. Validate the installer size, SHA-256 digest, product metadata, timestamped Authenticode trust and matching signing certificate. Unsigned and portable builds offer the releases page.
- Integrated production code signing into Windows packaging, including the Inno Setup uninstaller, signed binary checks and final artifact hashes. The release workflow requires signing for stable tags and permits unsigned previews when signing is unconfigured.
- Added Rust release selection, scheduling, digest and signature rejection tests, an opt-in live GitHub check, and browser and WebView2 tests for consent, offline retries, cached versions, manual upgrades and installation confirmation.
- Added a bilingual Windows Operation center for Explorer batches with live task counts, failure and skip details, interrupted runs and local history clearing. Keep 20 recent batches and details for the first 100 tasks per batch.
- Added confirmed undo for verified single-file outputs. The worker captures file identity and SHA-256 when publishing the output. Windows renames the verified file to a recoverable `.fliq-undo` backup without overwriting existing files. Enabled the Windows filesystem bindings for handle-based checks and renaming.
- Covered history retention, collisions, edited files, replacements, hard links, polling, language changes and confirmation state in Rust and browser tests. Added an isolated Explorer-to-WebView2 undo test and documented recovery in the README.
- Windows Settings now checks FFmpeg and PDFium locally, shows installation folders and offers consent-based installation for missing tools. Verification uses the existing pinned hashes and leaves damaged files untouched.
- Added offline ZIP and TGZ installation tests for cancellation, retry, integrity checks and cache reuse. Browser and WebView2 tests cover the transparent logo, draft preservation, read-only startup, Turkish tool labels and recovery after a damaged PDFium installation.
- Added a bilingual (English and Turkish) Next.js, TypeScript and Tailwind CSS website under `website/` defaulting to dark mode with a light/dark toggle, an interactive Windows File Explorer demo supporting `lake.webp`, `notes.md`, and `clip.mp4` alongside the real Windows 11 GIF capture, clean path-based section routes (`/{en,tr}/{demo,formats,privacy,download,faq}`) with consolidated canonicals to `/{en,tr}`, Schema.org JSON-LD (`SoftwareApplication`, `WebSite`, `Organization`), `/llms.txt`, `/manifest.webmanifest`, `sitemap.xml` and `robots.txt` directives, `308` root redirect, an `assets/formats.json`-driven format explorer, GitHub Releases download separation (stable vs preview with API fallback and 2 MiB upstream cap), HTTP security headers, Next.js 16.5.3 (0 `npm audit` vulnerabilities), local privacy and optional-tool documentation, the local development benchmark summary, SEO/OpenGraph metadata and Node unit tests.
- Prepared the website for Vercel deployment from the `website/` folder alone: `scripts/sync-formats.mjs` copies `assets/formats.json` into `website/src/data/formats.json` before `dev` and `build`, the catalog is bundled instead of read from disk at runtime, a test keeps the copy identical to the source, `.vercelignore` skips local build output, `vercel.json` pins the Next.js framework preset (a CLI-created project otherwise defaulted to "Other" and served only static files), and the site URL falls back to `VERCEL_PROJECT_PRODUCTION_URL` with hostname validation and tests.

### Changed

- Fixed horizontal overflow in mobile download cards and updated the website to describe the new preview features.
- Prepared Windows x64 setup and portable packages for v0.2.0-preview.3 and updated workspace versions, license listings and download instructions.

- Excluded `website/` from version control through the root `.gitignore`. The site, including its new SEO metadata (robots sitemap, web manifest, structured data and `llms.txt`), is deployed to Vercel directly from local files.
- Reduce output size on the fast NVENC conversion path by adjusting the VBR quality target from 23 to 24 without changing frame queues or passes. Documented the quality tradeoff and tested both targets, rate control and resolution boundaries.

- Accelerate large NVIDIA H.264 conversions with the P2 preset, up to two decoder threads and no B-frame reordering. Keep the four-surface queue and working-set guard. Added plan tests for resolution boundaries and encoder fallbacks, documented the file size tradeoff and added an optional benchmark duration threshold alongside the memory check.

- Target 600 decimal MB per conversion process tree. Serialize heavy work, keep small raster jobs parallel, request fewer decoder threads and reduce UHD encoder queues. Monitor Windows working sets through ProcessStatus and stop an FFmpeg attempt under memory pressure. Added scheduling, stream selection and filter tests.
- Rotate large RGB and RGBA photos in place using a bitset and pass RGB directly to WebP. Added EXIF rotation, buffer reuse and WebP equivalence tests.
- Sample benchmark memory more frequently, report peak bytes and support a failing `--max-mb` threshold after JSON output. Documented the target, limits and tradeoffs.

- Budget conversion workers and FFmpeg jobs using CPU availability, the configured thread limit and free RAM through the Windows SystemInformation feature. Bound decoder, filter and encoder threads and request fewer probe fields. Performance mode tries hardware H.264 compression with software fallback. Added tests for scheduling and encoder selection and documented profile limits.
- Render PDF pages directly into Rust image storage, reuse the allocation when flattening alpha and batch undo checksum reads. Added pixel and allocation reuse tests.

- Reorganized Settings with section navigation, responsive light and dark layouts, and persistent save actions. The header now uses the standalone gradient Q directly on the header background in both themes and the platform badge reads WINDOWS in both English and Turkish. Documented optional tool management in the README.

## [0.2.0-preview.2] - 2026-12-20

This unsigned Windows x64 preview adds image profiles, resizing, video compression and PDF page tools. Install the setup executable for the classic Explorer menu, or extract the portable ZIP and run `.\fliq.exe register` from that folder. On Windows 11, choose **Show more options** if necessary.

Check the SHA-256 of your download against `SHA256SUMS.txt`. The [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) remains available. Video and PDF operations may prompt for optional local tools.

### Added

- Add Web, Email and Social media profiles to the CLI and both Windows Explorer menus. Save up to four custom JPEG, PNG or WebP profiles in English or Turkish Settings. Apply orientation, resize and re-encode without source metadata while preserving originals and existing outputs.
- Compress videos to H.264 MP4 on Windows with three quality levels or a measured decimal KB limit. Preserve optional audio and publish only qualifying outputs without overwriting source files.
- Merge PDF files, split into individual pages and extract ordered page ranges through the shared PDFium engine. Stage outputs and preserve existing files and directories.
- Add video and PDF commands to the CLI, compatible shell menus and bilingual Settings. Update the generated format table and test batch dispatch, menu visibility, presets, size budgeting, real H.264/AAC output, PDF page order, collisions and settings persistence.
- Resize static JPEG, PNG and WebP images by percentage or bounding box and fit them to a decimal KB limit with measured output sizes, bounded quality and resolution, and collision-safe sibling files.
- Expose both commands in the CLI, classic and modern shell menus, and English and Turkish Settings. Keep distinct size requests separate in the worker queue.
- Refresh the generated format table and cover image limits, menu dispatch, queue behavior and Settings persistence in tests.

### Changed

- Reuse parsed translations across Explorer commands and share the locale handling code between the Windows extension and the application. Prepare conversion settings once per CLI batch and validate built-in profiles without allocating the entire preset list for each file.
- Move the original artwork into assets and remove the unused raster wordmark and its generator. Verify the README and its three illustrations when packaging portable builds.
- Use transparent light and dark theme wordmarks and a new GIF filename to avoid stale README previews. Include the new assets in the installer, portable ZIP and installer checks.
- Redraw the README animation in Windows 11 File Explorer and clarify the classic context menu path, showing the converted PNG beside its WebP source.

### Tests and packaging

- Test that a modified built-in profile cannot pass worker validation.
- Update workspace versions, the dependency license report and Windows download links for preview.2.
- Cover profile validation, dimensions, transparency, metadata, filename collisions, Explorer commands, queue deduplication, Settings drafts and a WebView2 round trip through the Windows batch worker. Invoke the Web profile through the actual Explorer DLL using a selectable build directory.
- Retry WebView2 port reads during startup when the file is locked or only partially written. Cover transient locks, incomplete lines, fallback paths and unexpected I/O errors.
- Isolate the Unix menu test executable from the configuration directory to avoid a name collision on case-insensitive macOS volumes.
- Enable WebView2 loopback debugging for fliq-settings.exe during the hosted Windows CI test, remove the temporary override afterward, and report process and profile diagnostics on startup timeout.

## [0.2.0-preview.1] - 2026-12-18

This Windows x64 preview includes the latest conversion engine and the new Settings window. Choose the installer for the Explorer menu or extract the portable ZIP and run `.\fliq.exe register` from that folder. Keep all three executables together.

### Before installing

- This is an unsigned preview. Verify the download against `SHA256SUMS.txt`. The [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) remains available.
- On Windows 11, use **Show more options**. The production-signed modern menu is not included.
- Settings requires WebView2. Some conversions require optional downloads, codecs, Pandoc or LibreOffice. See the [requirements](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/README.md).
- Clean Windows 10 and 11 desktop checks, interactive notifications, OneDrive sync and some external converters remain pending. Linux and macOS integrations are experimental and provided as source only.

### Added

- Windows 11 modern Explorer context menu shell extension (`fliq-shell`, `IExplorerCommand` with sparse MSIX identity package) alongside the classic HKCU registry fallback.
- Video and audio conversion pipeline (`mkv`, `mp4`, `mov`, `avi`, `webm`, `wav`, `flac`, `m4a`, `ogg`, `mp3`) via an on-demand SHA-256-verified FFmpeg build, including lossless remuxing, hardware-accelerated H.264 with OpenH264 fallback, palette-based GIF export, `extract-audio`, and toast cancellation.
- Document, PDF, spreadsheet, SVG, and HEIC conversions (`md`, `docx`, `odt`, `pptx`, `xlsx`, `csv`, `pdf`, `svg`, `heic`/`heif`), built-in `csv`/`xlsx`/`json` and `resvg` SVG rendering, on-demand hash-verified PDFium page export, external Pandoc and LibreOffice integration with 120-second process-tree timeout, Windows WIC HEIC decoding, and multi-image `combine-pdf`.
- `fliq-settings` Tauri 2 desktop Settings app for editing `config.toml` (quality sliders, per-extension enabled format toggles and drag-to-reorder, notifications, adaptive ordering, EN/TR language switcher, and Re-register menu).
- Local adaptive menu ordering stored in `usage.json` next to `config.toml` (zero telemetry), promoting the most-used target to the top after 5 conversions per source extension and toggleable via `adaptive_ordering`.
- Fluent (`fluent-bundle`) localization in English (`en`) and Turkish (`tr`) for context menus and the Settings UI, configured via `language` in `config.toml`.
- macOS Finder integration via `fliq register` / `fliq unregister` generating `FliqManaged` Finder Quick Action `.workflow` bundles in `~/Library/Services`, with architectural rationale in [ADR 0001](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/docs/adr/0001-macos-finder-integration.md).
- Linux file manager integration via `fliq register` / `fliq unregister` for Nautilus scripts, KDE Plasma / Dolphin service menus (`.desktop`), and Nemo actions (`.nemo_action`), plus `.deb`, AppImage, and Flatpak packaging scripts and manifests under `packaging/linux/`.
- Linux cross-platform clippy and test CI job in `.github/workflows/ci.yml`.
- Windows WebView2 and portable conversion tests, native Linux and macOS menu checks, and the [phase 10.5 verification record](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/docs/qa-phase-10.5.md).

### Changed

- Align workspace versions, Windows package metadata and download links for v0.2.0-preview.1.
- Include Settings in Windows installer, portable and developer builds. The Start shortcut opens Settings. Audit all three workspace members and include source links for the five approved MPL-2.0 dependencies.
- Default Linux packages to CLI builds. Debian and AppImage accept an explicitly selected Settings binary.
- Reduce development and test build size by limiting debug information for workspace crates and omitting it for third-party crates. Ignore generated Tauri schemas, document the cleanup procedure and require updates to this log. Cleared the local Cargo build directory after verification while retaining packaged builds in `dist/`.
- Stream XLSX output to the temporary file and serialize spreadsheet JSON one row at a time. Remove redundant CSV buffering. Verified byte-identical JSON and CSV exports against the phase 10.5 build on a 10,000-row sheet.
- Reuse WebP input bytes during compression and write the encoded buffer directly. Skip unnecessary RGBA conversion for opaque JPEG inputs and share white compositing with PDF export.
- Parse extensions using the existing format aliases and reuse an open file for signature, SVG and Office checks. Extend regression tests for aliases, long SVG prologues and transparency.

### Fixed

- Keep license report generation reproducible across Windows and Unix checkouts.
- Verify queue option retention, folder grouping and platform-specific error reporting. Test the pinned PDFium DLL cache on Windows and provision WebView2 for hosted UI checks.
- Preserve disabled targets when resetting menu order and translate the remaining Turkish settings labels.
- Protect existing Finder workflows and Linux launchers during registration and cleanup. Pass file names as separate arguments and omit unsupported Windows-only actions on Unix.
- Keep adaptive menu updates local to registered installations and count conversions using the detected source format.

## [0.1.0] - 2026-12-17

### Added

- Explorer sends work to one per-user worker. It groups requests over 300 ms, skips duplicate jobs and exits after three idle seconds.
- Batch notifications show a summary, an Open folder action for successful outputs and progress for more than 20 files.
- Compress JPEG, PNG and WebP copies. Keep the result only when it saves at least 3%.
- Remove EXIF, XMP and IPTC data from JPEG, PNG and WebP copies without re-encoding pixels. Keep ICC profiles.
- Configure image quality, lossless WebP, parallelism and notifications in `%APPDATA%\fliQ\config.toml`.
- Include an illustrated guide, dependency notices and WinGet manifests. Setup can open the README. Uninstall keeps settings and logs by default.

### Changed

- The console processes files in parallel and reports individual results.
- ICO output now includes 16, 32, 48 and 256 pixel frames.

### Fixed

- Write completed files in directories beyond the traditional Windows path length limit.

### Known limitations and verification

- **Fresh Windows 10 and 11 VM testing is pending.** Interactive Explorer menus, notification behavior, OneDrive sync, upgrade and uninstall prompts still need manual verification. See the [QA checklist](https://github.com/regexbaba/fliQ/blob/main/docs/qa-v0.1.md).
- Packages are unsigned. SmartScreen may warn when you open the installer. WinGet catalog publication is pending.
- Windows 11 uses Show more options. GIF conversion takes the first frame. Removing JPEG orientation data can change how a viewer displays the image.

## [0.0.1-preview] - 2026-12-16

### Added

- Convert PNG, JPEG, WebP, GIF, BMP, TIFF and ICO images from the command line or the classic Windows Explorer menu.
- Preserve the original file and choose a numbered output name when a destination already exists.
- Install for the current Windows user or use the portable ZIP. Both packages target Windows x64.
- Verify downloads with SHA256SUMS.txt.

### Known limitations

- On Windows 11, open **Show more options** to find fliQ.
- GIF conversion uses only the first frame.
- This preview is unsigned. Windows may display a SmartScreen warning.
- The installer and Explorer integration still need manual testing on a clean Windows account.
