#define MyAppName "OctoKing"
#define MyAppVersion "0.6.0"
#define MyAppPublisher "David William Beck"
#define MyAppURL "https://www.dwbeck.com"
#define MyAppExeName "octoking.exe"

[Setup]
AppId={{8D4F6C2B-5A19-4C3B-9E71-3F92A4C81B05}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} (Classic '98-Style Suite)
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL=https://www.dwbeck.com/blog/pasteking.html
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\OctoKing
DefaultGroupName=OctoKing
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=OctoKing_Setup_v{#MyAppVersion}
SetupIconFile=..\assets\icons\octoking.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=classic
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicons"; Description: "Create Desktop icons for OctoKing apps"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icons\*.ico"; DestDir: "{app}\assets\icons"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ARCHITECTURE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
; All individual shortcuts launch the ONE central executable with lazy module routing!
Name: "{group}\OctoKing Desktop"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\assets\icons\octopus.ico"; Comment: "OctoKing Classic '98-Style Desktop Hub"
Name: "{group}\OctoKing Notepad"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module notepad"; IconFilename: "{app}\assets\icons\notepad.ico"; Comment: "Classic multi-tab plain-text editor"
Name: "{group}\OctoKing Paint"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module paint"; IconFilename: "{app}\assets\icons\paint.ico"; Comment: "Classic pixel-editing paint studio"
Name: "{group}\OctoKing Search"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module search"; IconFilename: "{app}\assets\icons\search.ico"; Comment: "Fast local file search with video & Shorts property filters"
Name: "{group}\OctoKing Calc"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module calculator"; IconFilename: "{app}\assets\icons\calculator.ico"; Comment: "Standard, Scientific, and Programmer calculator"
Name: "{group}\OctoKing Explorer"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module explorer"; IconFilename: "{app}\assets\icons\explorer.ico"; Comment: "Dual-pane Classic file explorer with live preview"
Name: "{group}\OctoKing Sound Studio"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module sound"; IconFilename: "{app}\assets\icons\sound.ico"; Comment: "Audio waveform player, Sound Recorder, and SFX Synth"
Name: "{group}\OctoKing Image Viewer"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module image-viewer"; IconFilename: "{app}\assets\icons\image-viewer.ico"; Comment: "Image viewer with slideshow, zoom/pan, crop, and color adjustments"
Name: "{group}\OctoKing Archive Manager"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module archive"; IconFilename: "{app}\assets\icons\archive.ico"; Comment: "Browse, extract, quick-view, and create ZIP archives"
Name: "{group}\OctoKing Media Player"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module player"; IconFilename: "{app}\assets\icons\player.ico"; Comment: "Winamp-inspired music & video player with libVLC, EQ, playlists, and converter"
Name: "{group}\Get Additional Programs"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module programs"; IconFilename: "{app}\assets\icons\programs.ico"; Comment: "Free offline tools: PasteKing and SpeakKing"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"

; Optional Desktop shortcuts
Name: "{autodesktop}\OctoKing Desktop"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\assets\icons\octopus.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Paint"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module paint"; IconFilename: "{app}\assets\icons\paint.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Notepad"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module notepad"; IconFilename: "{app}\assets\icons\notepad.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Search"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module search"; IconFilename: "{app}\assets\icons\search.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Calc"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module calculator"; IconFilename: "{app}\assets\icons\calculator.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Explorer"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module explorer"; IconFilename: "{app}\assets\icons\explorer.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Sound Studio"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module sound"; IconFilename: "{app}\assets\icons\sound.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Image Viewer"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module image-viewer"; IconFilename: "{app}\assets\icons\image-viewer.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Archive Manager"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module archive"; IconFilename: "{app}\assets\icons\archive.ico"; Tasks: desktopicons
Name: "{autodesktop}\OctoKing Media Player"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module player"; IconFilename: "{app}\assets\icons\player.ico"; Tasks: desktopicons
Name: "{autodesktop}\Get Additional Programs"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--module programs"; IconFilename: "{app}\assets\icons\programs.ico"; Tasks: desktopicons

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
