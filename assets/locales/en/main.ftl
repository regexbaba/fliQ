# Explorer, Finder and file manager menu labels
menu-convert-to = Convert to { $format }
menu-resize = Resize
menu-fit-size = Fit file size
menu-compress-video = Compress video
ui-action-compress-video = { menu-compress-video }
menu-fit-video = Fit video to size
ui-action-fit-video = { menu-fit-video }
menu-merge-pdf = Merge PDFs
ui-action-merge-pdf = { menu-merge-pdf }
menu-split-pdf = Split PDF
ui-action-split-pdf = { menu-split-pdf }
menu-extract-pages = Extract PDF pages
menu-pages = page { $pages }
ui-action-extract-pages = { menu-extract-pages }
menu-compress = Compress
menu-strip = Remove location & metadata
menu-combine = Combine into PDF
menu-extract = Extract audio
menu-compress-pdf = Compress PDF
menu-extract-text = Extract text
menu-custom = Custom…
menu-resize-window = Resize…

# Settings window
ui-title = fliQ Settings
ui-waiting = Getting ready…
ui-subtitle = Your files stay on this computer.
ui-performance-mode = Resource usage
ui-mode-eco = Eco
ui-mode-balanced = Balanced
ui-mode-performance = Performance
ui-mode-hint = Controls how much of your computer fliQ uses at once. Performance tries GPU encoding first for video compression.
ui-section-quality = Quality & size
cli-raise-limit = Raise the file size limit and try again. If you used a profile, change its limit in Settings.
ui-jpeg-background = JPEG background
ui-jpeg-background-hint = Fills transparent areas when saving as JPEG.
ui-profile-limit = Limit (KB)
ui-profile-limit-error = Enter a file size limit from 1 to 1000000 KB or leave it blank.
ui-jpeg-quality = JPEG quality
ui-jpeg-quality-hint = Used when converting other formats to JPEG.
ui-webp-quality = WebP quality
ui-webp-lossless = Lossless WebP
ui-webp-lossless-hint = Keeps exact pixels; the WebP quality slider then controls compression effort.
ui-compress-jpeg-quality = Compress JPEG quality
ui-compress-jpeg-quality-hint = Used only by the "Compress" action on JPEG files.
ui-advanced = Advanced
ui-max-threads = Max threads (0 = auto)
ui-max-threads-hint = 0 lets the resource usage setting choose.
ui-section-behavior = General
ui-notifications = Desktop notifications
ui-adaptive-ordering = Put frequent formats first
ui-adaptive-hint = Moves your most used format to the top after 5 conversions on this computer.
ui-clear-usage = Reset usage history
ui-clear-usage-hint = Clears the local counts used for automatic ordering.
ui-menu-repair = Install or repair the menu
ui-menu-repair-hint = Saving updates the right-click menu automatically. On Windows 11, look under Show more options (Shift+F10) first. If fliQ is missing there too, use this.
ui-language = Language
ui-language-hint = Previews in this window immediately. Click Save to also update the right-click menu.
ui-theme = Theme
ui-theme-dark = Dark
ui-theme-light = Light
ui-theme-system = System
ui-section-actions = Actions in the menu
ui-actions-hint = Uncheck the ones you never use. They leave the menu of every file type.
ui-section-formats = Formats & order
ui-formats-hint = Choose an extension, pick which targets appear, and drag to reorder.
ui-reset-extension = Reset to default
ui-uses-label = uses
ui-save = Save
ui-unsaved = Unsaved changes
ui-reregister = Re-register menu
ui-working = Working…
ui-saved = Settings saved.
ui-saved-menu-updated = Settings saved and right-click menu updated.
ui-saved-menu-unchanged = Settings saved. Right-click menu needed no changes.
ui-saved-menu-none = Settings saved. Right-click menu is not installed.
ui-saved-menu-failed = Settings saved, but the right-click menu could not be updated.
ui-try-again = Try again
ui-reregistered = Right-click menu updated
ui-usage-cleared = Local usage history cleared
ui-images = Images
ui-video = Video
ui-audio = Audio
ui-documents = Documents
ui-other = Other
ui-no-matches = No matching extensions
ui-no-targets = No conversion targets
ui-customized = Customized
ui-sources = Source extensions
ui-filter = Filter extensions
ui-extensions = Extensions
ui-actions = Built-in actions
ui-targets = Target formats
ui-enable = Enable
ui-up = Move up
ui-down = Move down
ui-action-compress = { menu-compress }
ui-action-resize = { menu-resize }
ui-action-fit-size = { menu-fit-size }
ui-nav-operations = Operations
ui-nav-conversion = Conversion
ui-nav-menu = Right-click menu
ui-nav-tools = Tools and updates
ui-nav-general = General
ui-update-title = Updates
ui-update-current = Current version
ui-update-auto = Check automatically
ui-update-hint = Check GitHub when Settings opens, at most once a day. This preference is saved immediately.
ui-update-check = Check now
ui-update-checking = Checking for updates…
ui-update-latest = You’re up to date.
ui-update-available = New version
ui-update-install = Update
ui-update-confirm = Download and run setup
ui-update-cancel = Cancel
ui-update-installing = Downloading and verifying the installer…
ui-update-error = Update failed. Check your connection or visit Releases.
ui-update-manual = Use Releases to update this installation manually.
ui-update-launched = Setup started. Save your edits and close Settings.
ui-update-release = Releases ↗
ui-report-title = Report a problem
ui-report-hint = Opens a public GitHub form with only the versions below filled in. File names, paths and logs are not included.
ui-report-open = Open GitHub form ↗
ui-report-error = Could not open the form. Visit github.com/regexbaba/fliQ/issues.
ui-activity-title = Operation center
ui-activity-refresh = Refresh
ui-activity-empty = Nothing here yet. Right-click a file in Explorer and choose fliQ. On Windows 11, fliQ may be under Show more options.
ui-activity-running = In progress
ui-activity-completed = Completed
ui-activity-failed = Failed
ui-activity-failed-count = failed
ui-activity-skipped = Skipped
ui-activity-skipped-count = skipped
ui-activity-stills = first frame only
ui-activity-still = Only the first frame of this animated file was kept.
ui-activity-partials = incomplete source
ui-activity-partial = The source file is incomplete, so part of the picture may be missing.
ui-activity-help = How to fix
ui-activity-show = Show in File Explorer
ui-activity-missing = This file is no longer there. It may have been moved, renamed or deleted.
ui-activity-help-failed = Could not open the page. Visit fliqconvert.vercel.app/en/errors in your browser.
ui-activity-retry = Retry unfinished files
ui-activity-retry-started = Retrying. The new operation appears at the top.
ui-activity-retry-failed = Could not start the retry. Refresh the list and try again.
ui-activity-interrupted = Interrupted
ui-activity-cancelled = Cancelled
ui-activity-cancelled-count = cancelled
ui-activity-undo = Undo
ui-activity-undo-all = Undo all listed
ui-activity-confirm = Move to Recycle Bin
ui-activity-cancel = Cancel
ui-activity-undone = Undone
ui-activity-error = Could not update operation history. Try again.
ui-activity-changed = Cannot undo. The created file was changed, moved or is in use.
ui-activity-clear = Clear history
ui-activity-progress = Progress
ui-activity-hint = Undo moves the created file to the Recycle Bin. Originals stay unchanged.
ui-activity-truncated = Showing { $shown } of { $done } processed files. All unfinished files are listed.
ui-dep-tools = Optional tools
ui-dep-refresh = Check again
ui-dep-ffmpeg = Video and audio conversion, video compression
ui-dep-pdfium = Convert PDF pages to images, merge, split and extract pages
ui-dep-ready = Verified
ui-dep-missing = Not installed
ui-dep-system = Already on this computer
ui-dep-invalid = Verification failed
ui-dep-repair = Check folder permissions and move the damaged folder aside, then check again.
ui-dep-location = Installation folder
ui-dep-install = Install
ui-dep-install-ffmpeg = Install (~80 MB)
ui-dep-install-pdfium = Install (~4 MB)
ui-dep-stage-download = Downloading
ui-dep-stage-verify = Verifying
ui-dep-stage-unpack = Unpacking
ui-dep-checking = Checking local files…
ui-dep-installing = Installing…
ui-dep-cancelled = Installation cancelled.
ui-dep-failed = Installation failed. Check your network connection and folder permissions, then try again.
ui-dep-unavailable = Could not check local files. Try again.
ui-media-tools = Video & PDF
ui-video-quality = Video quality
ui-small = Small file
ui-balanced = Balanced
ui-high = High quality
ui-video-kb = Video size limit
ui-video-hint = Used only by "Fit video to size": accepts KB or MB, e.g. 25 MB.
ui-pdf-pages = PDF pages to extract
ui-pdf-hint = Example: 1,3-5. Numbering starts at 1.
ui-invalid-pages = Enter page numbers or ascending ranges, e.g. 1,3-5.
ui-invalid-video = Enter a video size limit from 1 KB to 10000 MB.
ui-resize = { menu-resize }
ui-resize-hint = Used only by "Resize": max width × height in pixels or 1–100%, never enlarges. HEIC photos are saved as JPEG.
ui-target-kb = Image size limit
ui-target-hint = Used only by "Fit file size": accepts KB or MB (e.g. 500 KB, 1.5 MB) and may reduce resolution. HEIC photos are saved as JPEG.
ui-invalid-resize = Enter 1–100% or dimensions up to 65535×65535 pixels (e.g. 1920x1080).
ui-invalid-target-kb = Enter an image size limit from 1 KB to 1000 MB.
ui-action-strip = { menu-strip }
ui-action-combine = { menu-combine }
ui-action-extract = { menu-extract }
ui-action-compress-pdf = { menu-compress-pdf }
ui-action-extract-text = { menu-extract-text }
ui-action-custom = { menu-custom }
ui-action-resize-window = { menu-resize-window }
ui-custom-title = Custom
ui-custom-aspect = Format
ui-custom-resize = Resize
ui-custom-fit = File size
ui-custom-pages = Pages
ui-custom-shrink = Compress
ui-custom-lock = Add password
ui-custom-unlock = Remove password
ui-custom-text = Extract text
ui-custom-portrait = Portrait
ui-custom-square = Square
ui-custom-landscape = Landscape
ui-custom-use-story = Reels, TikTok, Shorts, stories
ui-custom-use-pin = Pinterest
ui-custom-use-grid = Instagram profile grid
ui-custom-use-feed = Instagram and Facebook feed
ui-custom-use-square = Feed posts and profile pictures
ui-custom-use-classic = Tablets and slides
ui-custom-use-photo = Camera photos and prints
ui-custom-use-wide = YouTube and TV
ui-custom-fill = If the shape differs
ui-custom-fill-crop = Crop
ui-custom-fill-blur = Blur
ui-custom-fill-white = White
ui-custom-fill-black = Black
ui-custom-full = Keep the full resolution
ui-custom-full-hint = Off gives the exact size that platforms ask for.
ui-custom-video-hint = Videos become MP4 (H.264, AAC) and can be uploaded as they are.
ui-custom-limit = File size limit
ui-custom-limit-none = No limit
ui-custom-whatsapp = WhatsApp
ui-custom-discord = Discord
ui-custom-mail = E-mail
ui-custom-other = Other…
ui-custom-more = and { $count } more
ui-custom-mode = How to resize
ui-custom-mode-size = Size
ui-custom-mode-percent = Percentage
ui-custom-width = Width
ui-custom-height = Height
ui-custom-lock-ratio = Keep proportions
ui-custom-long-side = Longest side
ui-custom-percent = Scale
ui-custom-shape = If the shape differs
ui-custom-shape-stretch = Stretch
ui-custom-shape-color = Color
ui-custom-shape-transparent = Transparent
ui-custom-color = Background color
ui-custom-own-color = Image color
ui-custom-own-color-hint = Every picture gets its own color.
ui-custom-format = Save as
ui-custom-format-same = Original format
ui-custom-before = Now
ui-custom-after = New
ui-custom-unchanged = Nothing changes with these values.
ui-custom-others = Other files keep their own proportions.
ui-custom-fit-hint = Lowers quality first, then resolution if needed.
ui-custom-pages-label = Pages to keep
ui-custom-pages-hint = For example 1,3-5
ui-custom-shrink-hint = Pages look the same. Files that cannot get smaller are left alone.
ui-custom-password = Password
ui-custom-password-again = Password again
ui-custom-password-show = Show password
ui-custom-password-differs = The passwords differ.
ui-custom-lock-hint = fliQ does not keep the password. A forgotten one cannot be recovered.
ui-custom-unlock-hint = Saves a copy that opens without a password. You need to know the current one.
ui-custom-text-hint = Saves the text next to the file as TXT. Pictures are read by Windows on this computer.
ui-custom-combine = Combine
ui-custom-order-hint = All files become one PDF in this order. Drag a row or use its arrows.
ui-custom-order-files = { $count } files
ui-custom-order-page = 1 page
ui-custom-order-pages = { $count } pages
ui-custom-order-name = Sort by name
ui-custom-order-reverse = Reverse
ui-custom-order-up = Move up
ui-custom-order-down = Move down
ui-custom-order-changed = The files have changed. Check the order and start again.
ui-custom-start = Start
ui-custom-cancel = Cancel
ui-custom-copy-hint = Originals stay as they are.
ui-custom-mixed = These files have no option in common. Select files of one type.
ui-custom-invalid = Check the highlighted value.
ui-custom-failed = Could not start.

ui-profiles = Image profiles
ui-profile-hint = Works on JPEG, HEIC and still PNG or WebP images. Saves a new copy without metadata.
ui-profile-web = Web · WebP · max width 1920 px · 80%
ui-profile-email = Email · JPEG · 1280 × 1280 · 75%
ui-profile-social = Social media · JPEG · 1080 × 1350 · 85%
ui-profile-add = Add profile
ui-profile-name = Profile name
ui-profile-format = Format
ui-profile-width = Max width (px)
ui-profile-height = Max height (px)
ui-profile-quality = Quality (%)
ui-profile-remove = Remove
ui-profile-error = Use unique profile names, dimensions from 1 to 65535 and quality from 1 to 100.

# Error messages. Causes without a line here use the titles in assets/errors.json
error-install = Install { $tool } from { $url } and retry.
error-operation = this conversion or action is not available for { $format } files
error-start = { $tool } could not start
error-timeout = { $tool } exceeded the 120 second timeout

# Reasons for skipping a file
skip-format = already { $format }
skip-optimised = already optimised
skip-dimensions = already within dimensions
skip-size = already within size limit
skip-clean = already clean
skip-reduction = no size reduction
skip-video = already within video limit
skip-pages = no pages changed
skip-combined = already combined
skip-audio = no audio
skip-unlocked = no password to remove

# Command line
cli-warning = warning
cli-still = animated image, only the first frame was converted
cli-partial = the source file is incomplete, so part of the picture may be missing
cli-signature = unknown signature, assuming { $format } from the extension
cli-combined = Combined into { $path }
cli-remuxed = remuxed (lossless)
cli-help = Error codes explained: { $url }
cli-registered = Registered { $count } extensions.
cli-unregistered = Unregistered { $count } extensions.
cli-download = Download? [y/N]
cli-password = Password:

# Windows notifications
partial-note = { $count ->
    [one] { $count } source file is incomplete, so check the result
   *[other] { $count } source files are incomplete, so check the results
}
animation-note = { $count ->
    [one] { $count } animated file kept only its first frame
   *[other] { $count } animated files kept only their first frame
}
tool-ffmpeg = Video pack needed (~80 MB)
tool-pdfium = PDF renderer needed (~4 MB)
tool-ffmpeg-name = Video pack
tool-pdfium-name = PDF renderer
notify-ask = Download?
notify-download = Download
notify-cancel = Cancel
notify-open = Open folder
notify-details = Details
notify-install = Install { $tool } and retry the conversion.
notify-converting = Converting
notify-downloading = Downloading
notify-converting-files = Converting files
notify-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
notify-work = { $kind ->
    [format] converted to { $format }
    [converted] converted
    [compressed] compressed
    [resized] resized
    [cleaned] cleaned
    [split] split
    [pages] processed (pages extracted)
    [combined] combined into PDF
    [audio] extracted to MP3
    [locked] protected with a password
    [unlocked] saved without the password
    [text] read as text
   *[processed] processed
}
notify-part = { $kind ->
    [format] converted
    [converted] converted
    [compressed] compressed
    [resized] resized
    [cleaned] cleaned
    [split] split
    [combined] combined into PDF
    [audio] extracted to MP3
    [locked] protected with a password
    [unlocked] saved without the password
    [text] read as text
   *[processed] processed
}
notify-failed = { $count } failed
notify-cancelled = { $count } cancelled
activity-interrupted = fliQ closed before this file was finished
notify-skipped = { $count } skipped
notify-remuxed = { $count } remuxed (lossless)
