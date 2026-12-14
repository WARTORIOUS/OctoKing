# PROJECT OCTOKING
## Master Development Brief for Google Antigravity

**Project:** OctoKing Software  
**Codename:** Project Octopus  
**Platform:** Windows 10 and Windows 11, 64-bit, Mac and Linus ideally  
**Primary language:** Rust (or whatever works best) 
**Development environment:** Google Antigravity  
**Development methodology:** Multi-agent swarm  
**Distribution:** One standalone executable, with optional portable configuration and data files.

---

# 1. THE VISION

Build an exceptionally efficient, modular desktop application inspired by the software and visual design of Windows 95 and Windows 98.

Project Octopus is one enormous, multifunctional software application containing numerous independent utilities.

Think of it as an entire collection of classic Windows applications combined into one coherent programme.

The application should have:

- One central executable.
- One shared application engine.
- One consistent visual design language.
- Multiple independent application modules.
- An integrated desktop-style launcher.
- Independently functioning tools.
- Shared services and resources.
- Intelligent lazy loading.
- Minimal memory consumption.
- Extremely fast startup.
- No unnecessary background processes.

The guiding concept:

**One brain. Many tentacles.**

Each application is a different tentacle of the central Octopus.

A user should be able to open Notepad, Paint, Calculator, Sound Recorder or another utility without launching another executable.

Every module should open in its own movable, resizable internal window.

The result should feel like a complete collection of Windows 98 utilities living inside one exceptionally efficient modern application.

This is not a website, an Electron application or a collection of HTML mock-ups.

It must be genuine, working desktop software.

# 2. ARCHITECTURAL REQUIREMENTS

The architecture is critically important.

Build the application using Rust wherever practical.

Use a modular Rust workspace architecture during development, but compile the production application into ONE executable.

Modules should be logically separated in the source code but integrated into the final executable.

Do not create separate executables for individual utilities.

Do not require users to download additional modules.

Do not rely on external services or cloud infrastructure.

## 2.1 Central engine

Create a shared engine responsible for:

- Application lifecycle.
- Window management.
- Internal desktop environment.
- Module registration.
- Module initialisation.
- Module shutdown.
- Memory management.
- File handling.
- Clipboard integration.
- Drag and drop.
- Keyboard shortcuts.
- Settings and preferences.
- Theme management.
- Notifications.
- Shared application services.
- Error handling.
- Logging.

The central engine should initialise only the resources required to start the application.

## 2.2 Lazy loading

Implement genuine lazy initialisation.

When Octopus starts, do not initialise every application module.

For example:

Opening Octopus should initialise:
- Central engine.
- Desktop shell.
- Launcher.
- Essential shared resources.

Opening Notepad should initialise:
- Notepad interface.
- Text editing functionality.
- Required document services.

It should NOT initialise:
- Paint.
- Sound Recorder.
- Video playback.
- 3D tools.
- Other unrelated functionality.

When a module closes, release resources that are no longer needed, whilst preserving user documents and essential shared services.

Avoid unnecessary caching and duplicated resources.

## 2.3 Module interface

Create a consistent interface that every application module must implement.

Each module should support:

- Unique module identifier.
- Display name.
- Application icon.
- Initialisation.
- Shutdown.
- Window creation.
- Settings.
- Error handling.
- Resource cleanup.

The architecture must allow new modules to be added without rewriting the central engine.

Use compile-time module registration or an equivalent lightweight mechanism.

Avoid complicated dynamic plugin systems unless there is a compelling technical reason.

# 3. VISUAL DESIGN

The visual identity is fundamental.

Recreate the atmosphere of Windows 95 and Windows 98.

This should be a faithful homage, not a modern minimalist interpretation.

## 3.1 Visual characteristics

Use:

- Classic grey interface backgrounds.
- Traditional Windows-style blue title bars.
- Raised and recessed bevelled buttons.
- Square corners.
- Classic window borders.
- Traditional menu bars.
- Small toolbar icons.
- Status bars.
- Classic scrollbars.
- Pixel-inspired application icons.
- System-style dialogue boxes.
- Familiar Windows-era typography.

Use MS Sans Serif-style typography where available, with suitable fallbacks.

Avoid:
- Rounded modern interface elements.
- Excessive gradients.
- Glass effects.
- Modern floating cards.
- Unnecessary animations.
- Oversized controls.
- Mobile-style layouts.
- Modern minimalist styling.

The interface should immediately evoke the late 1990s.

## 3.2 Desktop environment

Create an internal desktop environment with:

- Desktop background.
- Desktop icons.
- Application launcher.
- Taskbar.
- System tray-style notification area.
- Application shortcuts.
- Running application indicators.
- Minimise and maximise controls.
- Movable and resizable windows.
- Window focus and z-order management.
- Right-click context menus.

Windows should overlap naturally.

Multiple applications must be usable simultaneously.

The desktop should remain responsive even when several applications are open.

## 3.3 Application launcher

Create an integrated Start-menu-inspired launcher.

Organise applications into categories:

- Accessories.
- Graphics.
- Documents.
- Audio and Video.
- Internet.
- Development.
- Productivity.
- System Tools.

Include application icons, names and short descriptions.

Provide application search.

Allow users to pin favourite utilities.

# 4. APPLICATION MODULES

Develop the following applications as separate modules within the same executable.

Each application must have a genuinely functional interface.

Do not create placeholder buttons or pretend functionality.

## MODULE 01: NOTEPAD

A faithful recreation of classic Windows Notepad.

Features:
- New document.
- Open.
- Save.
- Save As.
- Multiple document tabs.
- Undo and redo.
- Find.
- Replace.
- Go to line.
- Word wrap.
- Status bar.
- Line and column indicators.
- Font selection.
- Font size.
- Encoding selection.
- UTF-8 support.
- Plain-text file support.
- Keyboard shortcuts.

Prioritise fast opening, low memory usage and immediate text input.

## MODULE 02: WORDPAD PLUS

A lightweight rich-text editor inspired by Windows WordPad.

Features:
- Rich-text editing.
- Bold, italic and underline.
- Font selection.
- Font sizing.
- Text alignment.
- Bullets and numbered lists.
- Tables where practical.
- Image insertion.
- Hyperlinks.
- Page layout.
- Printing.
- Document export.

Additional programming assistance:
- Recognise common programming languages.
- Offer basic syntax highlighting.
- Provide simple code suggestions.
- Include a reference panel for programming syntax.
- Support plain-text code documents.

Keep the editor lightweight.

## MODULE 03: PAINT 95

A faithful recreation of classic Windows Paint.

Features:
- Pencil.
- Brush.
- Eraser.
- Colour picker.
- Fill tool.
- Spray tool.
- Line tool.
- Rectangle.
- Rounded rectangle.
- Ellipse.
- Polygon.
- Text tool.
- Selection tools.
- Copy and paste.
- Undo and redo.
- Canvas resizing.
- Zoom.
- Colour palette.
- Custom colours.

File support:
- PNG.
- JPEG.
- BMP.
- GIF where practical.

Preserve the original simplicity and pixel-editing experience.

## MODULE 04: CALCULATOR

Classic calculator interface.

Modes:
- Standard.
- Scientific.
- Programmer.
- Unit conversion.

Features:
- Keyboard input.
- Calculation history.
- Memory functions.
- Decimal, hexadecimal, binary and octal conversion.
- Clipboard integration.

## MODULE 05: SOUND RECORDER

Classic Windows Sound Recorder-inspired application.

Features:
- Audio recording.
- Microphone selection.
- Playback.
- Pause and stop.
- Waveform display.
- Trimming.
- Selection.
- Volume adjustment.
- Audio export.

Support WAV and other practical modern formats.

Do not initialise audio devices until the module is opened.

## MODULE 06: MEDIA PLAYER

A classic desktop media player.

Features:
- Audio playback.
- Video playback.
- Playlists.
- Playback controls.
- Volume.
- Seek bar.
- Repeat.
- Shuffle.
- Media library.
- File associations where appropriate.

Use efficient decoding libraries.

Do not initialise video-decoding resources until required.

## MODULE 07: EXPLORER

A Windows 98-inspired file manager.

Features:
- Folder navigation.
- File browsing.
- Copy.
- Cut.
- Paste.
- Rename.
- Delete.
- Create folders.
- File properties.
- Search.
- File previews.
- Drag and drop.
- Address bar.
- Navigation history.
- Detailed and icon views.

Respect Windows file permissions.

Provide appropriate confirmation before destructive operations.

## MODULE 08: CHARACTER MAP

Features:
- Font browsing.
- Character grid.
- Unicode character inspection.
- Character descriptions where available.
- Copy selected characters.
- Build custom character strings.
- Font selection.
- Symbol search.

## MODULE 09: CARDFILE

A digital index-card application.

Features:
- Create cards.
- Edit cards.
- Delete cards.
- Search.
- Categories.
- Tags.
- Card navigation.
- Local saving.
- Export and import.

## MODULE 10: CALENDAR

Features:
- Monthly calendar.
- Daily and weekly views.
- Appointments.
- Reminders.
- Recurring events.
- Task lists.
- Local storage.
- Search.

## MODULE 11: IMAGE VIEWER

A lightweight image viewing and editing utility.

Features:
- Image browsing.
- Zoom.
- Rotation.
- Cropping.
- Resizing.
- Basic colour adjustments.
- Slideshow.
- Image information.

## MODULE 12: ARCHIVE MANAGER

A classic archive-management utility.

Features:
- Open ZIP files.
- Create ZIP archives.
- Extract files.
- Inspect archive contents.
- Compression settings.
- Drag and drop.
- Password-protected archive support where practical.

Use established, maintained libraries rather than implementing compression algorithms from scratch.

## MODULE 13: SYSTEM MONITOR

A retro system monitoring utility.

Features:
- CPU usage.
- RAM usage.
- Disk usage.
- Network activity.
- Live graphs.
- Process information where available.
- Refresh intervals.
- Historical graphs for the current session.

Keep monitoring disabled unless the module is open.

## MODULE 14: FRONT PAGE

An ambitious visual website-building application.

Features:
- Visual HTML editor.
- Page preview.
- HTML source editor.
- CSS editing.
- Basic page elements.
- Image insertion.
- Hyperlinks.
- Tables.
- Local project saving.
- Website preview.

Generate standards-compliant modern HTML and CSS.

## MODULE 15: 3D STUDIO

A simple 3D modelling and animation utility.

Features:
- Basic 3D primitives.
- Object selection.
- Translation.
- Rotation.
- Scaling.
- Camera controls.
- Materials.
- Lighting.
- Basic animation timeline.
- Export where practical.

This is an advanced module. Prioritise the core applications first.

# 5. SHARED SERVICES

Applications must communicate through shared services rather than implementing the same functionality independently.

Build:

**Clipboard service**
- Text.
- Images.
- File references.

**File service**
- Open.
- Save.
- Save As.
- File dialogues.
- File type detection.

**Settings service**
- Application preferences.
- Global preferences.
- Theme settings.
- Recent documents.

**Notification service**
- Save confirmations.
- Errors.
- Warnings.
- Completion messages.

**Window service**
- Internal windows.
- Focus.
- Position.
- Size.
- Z-order.
- Minimise.
- Maximise.

**Audio service**
- Shared audio-device management.
- Playback coordination.
- Recording coordination.

**Printing service**
- Shared print-dialogue infrastructure.
- Application-specific print rendering.

# 6. PERFORMANCE REQUIREMENTS

Performance is a primary design requirement.

Do not sacrifice efficiency for convenience.

Targets should be measured on a representative Windows 10/11 computer.

Initial engineering targets:

- Cold startup: aim for under 500 ms.
- Warm startup: aim for under 200 ms.
- Idle CPU usage: effectively zero apart from essential operating-system activity.
- No unnecessary background polling.
- No unnecessary network activity.
- Minimal memory allocation during idle operation.
- No unnecessary background threads.
- Release module-specific resources when appropriate.
- Avoid duplicated libraries and resources.
- Responsive interfaces under normal workloads.

These are targets, not claims. Measure actual performance and document results.

Use release builds with appropriate optimisation.

Investigate:
- Link-time optimisation.
- Dead-code elimination.
- Binary size reduction.
- Efficient asset embedding.
- Lazy initialisation.
- Memory profiling.
- Startup profiling.

Do not compromise application correctness to achieve benchmark numbers.

# 7. TECHNOLOGY SELECTION

Rust is the preferred primary language.

Before implementation, the lead architect must evaluate suitable GUI approaches.

Consider:
- egui.
- Slint.
- Iced.
- Native Windows APIs.
- Other mature Rust GUI libraries where appropriate.

Choose an approach based on:

1. Startup speed.
2. Memory consumption.
3. Rendering efficiency.
4. Windows compatibility.
5. Ability to recreate classic Windows interfaces.
6. Internal multi-window management.
7. Long-term maintainability.
8. Licence compatibility.

Prefer a lightweight, cohesive interface architecture.

Avoid Electron and unnecessary web runtimes.

Use established libraries for specialised functionality rather than reinventing complex systems.

Keep third-party dependencies to a sensible minimum.

Document major technology decisions.

# 8. DISTRIBUTION

The finished product should be distributed as one executable.

Prefer a standalone portable EXE.

Requirements:
- No separate application executables.
- No mandatory installer.
- No mandatory internet connection.
- No accounts.
- No subscriptions.
- No telemetry.
- No advertising.
- No cloud dependency.
- No unnecessary background services.

Where practical, embed application assets and resources into the executable.

Store user data separately in an appropriate local application-data directory.

Support a portable-data mode where practical.

The user should be able to download Octopus, double-click it and start using it.

# 9. GOOGLE ANTIGRAVITY SWARM INSTRUCTIONS

Use a coordinated multi-agent development swarm.

Do not have every agent independently design the entire application.

The swarm must have a central architecture and clear ownership boundaries.

## AGENT 1: LEAD ARCHITECT / ORCHESTRATOR

Responsibilities:
- Own the overall project.
- Define architecture.
- Establish coding standards.
- Define module interfaces.
- Coordinate the swarm.
- Assign tasks.
- Resolve conflicting implementations.
- Review integration.
- Maintain the master development plan.
- Approve major architectural changes.

The lead agent must maintain a single source of truth for architecture and project decisions.

No agent may independently change core architectural contracts without approval.

## AGENT 2: RUST CORE ENGINE SPECIALIST

Responsibilities:
- Central application engine.
- Module registration.
- Lazy initialisation.
- Resource lifecycle.
- Shared services.
- Error handling.
- Application configuration.

## AGENT 3: DESKTOP UI SPECIALIST

Responsibilities:
- Desktop environment.
- Window manager.
- Taskbar.
- Launcher.
- Menus.
- Dialogues.
- Retro visual design.
- Theme system.

## AGENT 4: TEXT APPLICATION SPECIALIST

Responsibilities:
- Notepad.
- WordPad Plus.
- Character Map.
- Cardfile.

## AGENT 5: GRAPHICS SPECIALIST

Responsibilities:
- Paint 95.
- Image Viewer.
- 3D Studio.

## AGENT 6: MULTIMEDIA SPECIALIST

Responsibilities:
- Sound Recorder.
- Media Player.
- Audio services.
- Media playback.

## AGENT 7: SYSTEM UTILITIES SPECIALIST

Responsibilities:
- Calculator.
- Explorer.
- Archive Manager.
- System Monitor.
- Calendar.

## AGENT 8: QUALITY ASSURANCE AND PERFORMANCE SPECIALIST

Responsibilities:
- Automated tests.
- Integration testing.
- Performance benchmarking.
- Memory profiling.
- Startup profiling.
- Error detection.
- Regression testing.
- Windows compatibility.

Agents may work in parallel on clearly separated tasks.

The lead architect must prevent conflicting edits to shared files.

Agree interfaces and contracts before parallel implementation begins.

If the available swarm cannot support all eight agents simultaneously, work in coordinated batches.

Do not create unnecessary agents simply to increase agent count.

# 10. DEVELOPMENT METHODOLOGY

Develop the application incrementally.

Do not attempt to build all fifteen applications simultaneously.

## PHASE 1: FOUNDATION

Build:
- Rust project.
- Central executable.
- Application engine.
- Desktop shell.
- Window manager.
- Retro theme.
- Launcher.
- Module registry.
- Lazy initialisation.
- Shared settings.
- Basic file handling.

Deliverable: a working Octopus desktop with a functional launcher.

## PHASE 2: FIRST APPLICATIONS

Build:
- Notepad.
- Calculator.
- Character Map.
- Cardfile.

Deliverable: four functional utilities integrated into the desktop.

## PHASE 3: CREATIVE APPLICATIONS

Build:
- Paint 95.
- WordPad Plus.
- Image Viewer.

Deliverable: functional text and graphics applications.

## PHASE 4: MULTIMEDIA

Build:
- Sound Recorder.
- Media Player.

Deliverable: working audio recording and playback.

## PHASE 5: PRODUCTIVITY

Build:
- Explorer.
- Calendar.
- Archive Manager.
- System Monitor.

Deliverable: a comprehensive productivity environment.

## PHASE 6: ADVANCED APPLICATIONS

Build:
- Front Page.
- 3D Studio.

Deliverable: advanced creative utilities.

## PHASE 7: OPTIMISATION AND RELEASE

Perform:
- Full integration testing.
- Memory profiling.
- Performance benchmarking.
- Startup optimisation.
- Executable-size optimisation.
- Security review.
- Error handling review.
- Documentation.
- Release packaging.

Deliverable: one working standalone executable.

# 11. TESTING REQUIREMENTS

Every application must be tested individually and as part of the complete environment.

Test:

- Application startup.
- Application shutdown.
- Opening multiple applications.
- Moving windows.
- Resizing windows.
- Minimising and maximising.
- Keyboard shortcuts.
- File opening.
- File saving.
- Clipboard operations.
- Drag and drop.
- Error handling.
- Resource cleanup.
- Module initialisation.
- Module shutdown.

Specifically test that opening Notepad does not initialise unrelated modules.

Test that closing an application releases its resources appropriately.

Test that opening and closing applications repeatedly does not cause memory leaks.

Test that one malfunctioning module does not crash the entire application wherever practical.

Maintain automated regression tests.

# 12. DEVELOPMENT RULES

These rules are mandatory.

1. Build real software, not mock-ups.
2. Do not create placeholder functionality.
3. Do not silently ignore errors.
4. Do not duplicate shared functionality.
5. Do not introduce unnecessary dependencies.
6. Do not use cloud services for core functionality.
7. Do not create separate executables for modules.
8. Do not initialise every module at startup.
9. Keep source code organised and maintainable.
10. Use meaningful naming conventions.
11. Document complex functionality.
12. Test every significant feature.
13. Do not claim a feature works until it has been tested.
14. Keep the visual design consistent.
15. Preserve the original Windows-era aesthetic.
16. Prioritise working functionality over feature quantity.
17. Do not overwrite or destroy existing project files without checking their contents.
18. Do not leave unfinished placeholder code disguised as completed functionality.

Use original names, icons and artwork. Do not distribute Microsoft-owned branding or assets without appropriate permission.

# 13. PROJECT DOCUMENTATION

Maintain these documents throughout development:

- README.md
- ARCHITECTURE.md
- DEVELOPMENT_PLAN.md
- MODULE_SPECIFICATIONS.md
- PERFORMANCE_REPORT.md
- TESTING_REPORT.md
- CHANGELOG.md
- BUILD_INSTRUCTIONS.md

Update documentation as the project evolves.

Record:
- Implemented features.
- Outstanding work.
- Known bugs.
- Architectural decisions.
- Performance measurements.
- Dependency changes.

# 14. FIRST TASK: SWARM PLANNING

Before writing substantial application code:

1. Inspect the existing workspace.
2. Establish whether an existing project needs to be preserved.
3. Analyse the technical requirements.
4. Select the appropriate Rust GUI framework.
5. Design the module architecture.
6. Define module interfaces.
7. Define the central engine.
8. Agree file ownership between agents.
9. Produce an implementation roadmap.
10. Identify technical risks.

Have the lead architect review and approve the proposed architecture.

Then begin implementation.

Do not spend excessive time planning. Once the architecture is agreed, produce a working foundation and iterate.

# 15. DEFINITION OF SUCCESS

Project Octopus succeeds when:

- One executable launches the entire environment.
- The desktop looks and behaves like a classic Windows desktop.
- Applications open in their own internal windows.
- Each application has its own distinctive interface.
- All implemented tools perform their advertised functions.
- Modules initialise only when needed.
- Common functionality is shared.
- Memory usage remains sensible.
- Startup is exceptionally fast.
- Multiple applications can operate simultaneously.
- Files can be opened, edited and saved locally.
- The application operates without an internet connection.
- The final distribution does not require fifteen separate downloads.

The final result should be a remarkably capable, lightweight, self-contained desktop utility.

**Make it feel like 1998. Engineer it like 2026.**

The priority is a genuinely excellent piece of software, not merely an impressive demonstration.

Begin with the architecture, establish the swarm, build the foundation and continue through the development phases until the working product is delivered.

# 16. CROSS-PLATFORM DEVELOPMENT AND DISTRIBUTION

## 16.1 Core objective

Project Octopus must be a genuinely cross-platform application.

The intention is to make the complete Octopus experience available to users of:

- Windows 10 and Windows 11 (64-bit).
- macOS (Apple Silicon and Intel where practical).
- Linux (64-bit, supporting major distributions).

Cross-platform compatibility must be considered from the beginning of development, not added as an afterthought.

A Windows user, Mac user and Linux user should all receive essentially the same applications, functionality and visual experience.

## 16.2 Shared architecture

Use a shared Rust codebase wherever practical.

All application modules should work across supported operating systems without maintaining separate implementations.

Avoid unnecessary operating-system-specific dependencies.

Where platform-specific functionality is required, implement it through clearly separated platform abstraction layers.

Examples include:

- File system access.
- File dialogues.
- Clipboard integration.
- Audio device access.
- Printing.
- Keyboard shortcuts.
- Window management.
- Drag and drop.
- System information.
- Application configuration.
- Native operating-system integration.

The central application engine should expose consistent interfaces to every module, regardless of the operating system.

## 16.3 GUI framework selection

Cross-platform support must be a major consideration when selecting the Rust GUI framework.

Evaluate frameworks such as:

- egui.
- Slint.
- Iced.
- Other suitable native Rust GUI frameworks.

The chosen framework must support Windows, macOS and Linux.

Prioritise:

1. Fast startup.
2. Low memory consumption.
3. Consistent rendering.
4. Reliable multi-window management.
5. Keyboard and mouse interaction.
6. Custom Windows 95/98-inspired styling.
7. Long-term maintainability.
8. Cross-platform compatibility.

Do not build the application around Windows-only APIs.

Windows-specific APIs may be used behind platform abstraction layers where necessary.

The retro visual appearance must remain consistent across operating systems.

## 16.4 Platform-specific builds

Produce separate native builds for each operating system.

**Windows**
- Standalone OCTOPUS.exe.
- Portable ZIP distribution.
- Optional installer.
- Windows 10 and 11 compatibility.

**macOS**
- Native OCTOPUS.app bundle.
- ZIP distribution.
- Optional DMG distribution.
- Apple Silicon support.
- Intel Mac support where practical.
- Appropriate code signing and notarisation guidance.

**Linux**
- AppImage distribution where practical.
- TAR.GZ portable distribution.
- Optional DEB package.
- Support for common desktop environments.

Each distribution must contain the complete application.

Users must not need to download individual modules.

## 16.5 The single-executable principle

Preserve the fundamental Project Octopus philosophy:

ONE APPLICATION. ONE SHARED ENGINE. MANY MODULES.

The production application should contain all compiled application modules within its platform-specific executable or application bundle.

Do not create separate executables for Notepad, Paint, Calculator or other utilities.

Platform packaging may require supporting files, application bundles or libraries. These are acceptable where technically necessary.

The objective is one complete downloadable product per platform, not one universal binary for every operating system.

## 16.6 Cross-platform testing

Test the application on all three operating systems.

Verify:

- Application startup.
- Window management.
- Multiple simultaneous windows.
- File opening and saving.
- Clipboard functionality.
- Keyboard shortcuts.
- Drag and drop.
- Audio recording and playback.
- Image handling.
- Printing where supported.
- Application shutdown.
- Module initialisation and unloading.
- Memory consumption.
- Performance.

Do not assume that functionality working on Windows automatically works on macOS or Linux.

Document platform-specific limitations.

## 16.7 GitHub distribution

Prepare the repository for public GitHub hosting.

Include:

- Complete source code.
- README.md.
- BUILD_INSTRUCTIONS.md.
- ARCHITECTURE.md.
- PROJECT_SPECIFICATION.md.
- Licence information.
- Dependency information.
- Release notes.

Investigate GitHub Actions for automated cross-platform builds.

Where practical, configure automated builds for Windows, macOS and Linux.

Publish the resulting binaries through GitHub Releases.

Provide clear download instructions for each operating system.

Users should not need to understand Rust, Cargo or software compilation to use the finished application.

## 16.8 Performance consistency

Performance remains a priority on every platform.

Benchmark startup time, idle memory consumption and application responsiveness separately on Windows, macOS and Linux.

Do not optimise Windows at the expense of other platforms.

Maintain the same architectural principles:

- Lazy module initialisation.
- Minimal background activity.
- Shared resources.
- No unnecessary network connections.
- No telemetry.
- No mandatory cloud services.
- No unnecessary runtime dependencies.

## 16.9 Development priority

Develop the shared architecture first.

Establish a working foundation that can compile and launch on all three operating systems before expanding the application collection.

The first milestone must include:

1. Shared Rust application engine.
2. Cross-platform GUI framework.
3. Retro desktop environment.
4. Application launcher.
5. Internal window manager.
6. Notepad.
7. Calculator.
8. Successful builds on Windows, macOS and Linux.

Only after this foundation has been verified should the team expand into the remaining applications.

**The ultimate objective: Build once, distribute everywhere.**

Project Octopus should feel like a little piece of 1998 computing, available to everyone regardless of which computer they own.

# 17. INDIVIDUAL APPLICATION SHORTCUTS AND MODULE LAUNCHING

## 17.1 Core objective

Although Project Octopus is distributed as one central application, users must be able to launch individual modules directly from their operating system.

The experience should resemble installing a traditional collection of independent desktop applications.

Users should see separate application shortcuts for:
- Octopus Desktop
- Notepad
- WordPad
- Paint
- Calculator
- Sound Recorder
- Media Player
- Explorer
- Character Map
- Calendar
- Other installed modules.

Each shortcut must have its own application name and distinctive icon.

IMPORTANT: These shortcuts must all launch the same underlying Octopus executable. Do not create separate executable files for individual applications.

## 17.2 Command-line module dispatch

Implement a central command-line argument system.

Examples:

Octopus.exe
Octopus.exe --module notepad
Octopus.exe --module paint
Octopus.exe --module calculator
Octopus.exe --module wordpad
Octopus.exe --module sound-recorder

When a module is requested:

1. Initialise the central engine.
2. Parse the requested module identifier.
3. Initialise only the requested module.
4. Open its interface immediately.
5. Avoid loading unrelated modules.
6. Preserve the ability to open additional modules later.

Support additional arguments for opening specific files.

Example:

Octopus.exe --module notepad --open "C:\Documents\example.txt"

Octopus.exe --module paint --open "C:\Pictures\example.png"

The application should validate arguments and handle invalid requests gracefully.

## 17.3 Individual desktop shortcuts

During installation or setup, create individual shortcuts for every available application.

Each shortcut must:
- Point to the central Octopus executable.
- Supply the appropriate module argument.
- Display the correct application name.
- Use the correct individual application icon.
- Appear in the appropriate Start Menu folder.
- Optionally appear on the desktop.
- Be removable without affecting the underlying application.

Users should be able to launch Notepad directly without opening the Octopus launcher first.

## 17.4 Individual application icons

Create a consistent family of distinctive application icons.

Requirements:
- Authentic Windows 95/98-inspired visual language.
- Individually recognisable designs.
- Consistent dimensions and visual style.
- Appropriate resolution variants.
- Windows ICO support.
- macOS ICNS support.
- Linux-compatible PNG icons.

Create original artwork inspired by classic computing. Do not redistribute Microsoft-owned artwork without permission.

The main Octopus application should also have its own distinctive master icon.

## 17.5 Single-instance handling

Implement intelligent single-instance behaviour.

If Octopus is already running and a user launches another module shortcut:

1. Detect the existing Octopus process.
2. Communicate the new launch request to it.
3. Open the requested module in the existing application.
4. Avoid starting another copy of the central engine.

For example, if Notepad is already open and the user launches Paint, Paint should appear as another internal window within the existing Octopus instance.

Support multiple simultaneous application windows.

Provide safe inter-process communication and handle failed connections gracefully.

## 17.6 Operating-system integration

Windows:
- Create individual Start Menu shortcuts.
- Support optional desktop shortcuts.
- Support individual application icons.
- Provide an optional installer or shortcut-registration utility.
- Support Windows file associations where appropriate.

macOS:
- Provide individual launch entries for application modules.
- Investigate lightweight launcher bundles or another reliable mechanism for passing module arguments.
- Preserve the shared underlying executable and application engine.
- Support individual application icons.

Linux:
- Generate individual .desktop launcher entries.
- Provide application names, icons and module launch arguments.
- Support installation into appropriate application-menu locations.

All operating systems must provide an equivalent user experience.

## 17.7 File associations

Where appropriate, allow users to associate supported file types with individual Octopus modules.

Examples:
- TXT files -> Notepad.
- RTF files -> WordPad.
- Supported image files -> Paint or Image Viewer.
- Supported audio files -> Media Player.

Associations must be optional and configurable.

Respect existing operating-system defaults and obtain user permission before changing them.

## 17.8 Installation and portable operation

The installation process should offer:
- Create application shortcuts.
- Create desktop shortcuts.
- Register file associations.
- Add Octopus to the application menu.
- Choose which module shortcuts to install.

The portable ZIP distribution should also include a straightforward shortcut-registration option.

Uninstalling Octopus should remove shortcuts and registrations created by Octopus without deleting user documents.

## 17.9 Architectural requirement

Individual shortcuts are launch interfaces, not individual applications.

There must remain:
- One central executable per platform.
- One shared engine.
- One module registry.
- One shared resource system.
- Lazy-loaded application modules.

No individual shortcut should require a separate application executable.

## 17.10 Acceptance tests

Verify that:
1. Every installed module has its own recognisable shortcut.
2. Every shortcut launches the correct module.
3. Every shortcut points to the central application.
4. Launching Notepad does not initialise Paint or multimedia modules.
5. Opening another module while Octopus is running uses the existing process.
6. Opening a supported file launches the appropriate module.
7. Shortcuts work after moving the portable application folder where supported.
8. Shortcut removal does not damage the application.
9. All supported operating systems provide equivalent functionality.

The user should experience Octopus as a complete collection of individual applications, whilst the underlying architecture remains one efficient, unified programme.