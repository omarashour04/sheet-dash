; sheet-dash-Setup.exe: installs the finished program for this Windows user. No admin rights needed.
; Built by setup\build-setup.ps1:  ISCC /DAppVersion=<ver> /DExe=<path> sheet-dash.iss

#ifndef Exe
  #error Run build-setup.ps1 instead of compiling this file directly
#endif
; A trial build (/DAppKey=sheet-dash-trial) installs beside the real app without touching it
#ifndef AppKey
  #define AppKey "sheet-dash"
#endif
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={#AppKey}
AppName=sheet-dash
AppVersion={#AppVersion}
AppVerName=sheet-dash {#AppVersion}
AppPublisher=Whobuiltdis
DefaultDirName={autopf}\{#AppKey}
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename={#AppKey}-Setup-{#AppVersion}
SetupIconFile=..\app\icons\icon.ico
UninstallDisplayIcon={app}\sheet-dash.exe
UninstallDisplayName={#AppKey}
; the app's look: warm paper or petrol, whichever Windows is set to
WizardStyle=modern dynamic windows11 hidebevels
WizardSizePercent=120,120
WizardBackColor=#fbf8f0
WizardBackColorDynamicDark=#18272e
WizardBackImageFile=art\back-light.png
WizardBackImageFileDynamicDark=art\back-dark.png
WizardBackImageOpacity=255
WizardImageFile=art\side-*.png
WizardImageFileDynamicDark=art\side-*.png
WizardSmallImageFile=art\logo-*.png
WizardSmallImageFileDynamicDark=art\logo-*.png
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: "desktop"; Description: "Add a desktop shortcut"
Name: "startmenu"; Description: "Add a Start menu shortcut"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "sheet-dash.exe"; Flags: ignoreversion

[Icons]
Name: "{autodesktop}\{#AppKey}"; Filename: "{app}\sheet-dash.exe"; Tasks: desktop
Name: "{autoprograms}\{#AppKey}"; Filename: "{app}\sheet-dash.exe"; Tasks: startmenu

[Run]
Filename: "{app}\sheet-dash.exe"; Description: "Open sheet-dash now"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
; The window's cache only. Saved themes, in %APPDATA%\sheet-dash, are the user's and stay.
Type: filesandordirs; Name: "{localappdata}\app.sheetdash.desktop"

[Messages]
WelcomeLabel1=Welcome to sheet-dash
WelcomeLabel2=This installs sheet-dash, which turns an Excel or CSV file into a dashboard, on this PC.%n%nIt works offline. If it is already installed, this updates it and keeps your themes.
FinishedHeadingLabel=sheet-dash is ready
FinishedLabel=Drop a spreadsheet on the window.%n%nTo let an AI assistant use it, click "Use with AI" in the app.
UninstalledAll=sheet-dash was removed. Your spreadsheets, exported dashboards and saved themes were kept.

[Code]
{ The window is drawn by Microsoft's WebView2, which Windows 11 includes. }
function HasWebView: Boolean;
var
  v, k: String;
begin
  k := 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\' + k, 'pv', v) or
             RegQueryStringValue(HKCU, 'Software\' + k, 'pv', v)) and (v <> '') and (v <> '0.0.0.0');
end;

function InitializeSetup: Boolean;
begin
  Result := HasWebView;
  if not Result then
    SuppressibleMsgBox('sheet-dash needs Microsoft Edge WebView2, which is missing on this PC. Install the "Evergreen Runtime" ' +
      'from Microsoft''s WebView2 page, then run this setup again.', mbError, MB_OK, IDOK);
end;

{ The wizard's style picks the text colour unless told not to. }
procedure WhiteText(L: TNewStaticText);
begin
  L.StyleElements := L.StyleElements - [seFont];
  L.Font.Color := clWhite;
end;

procedure InitializeWizard;
var
  By: TNewStaticText;
begin
  WizardForm.WelcomeLabel1.Font.Name := 'Bahnschrift';
  WizardForm.WelcomeLabel1.Font.Size := 20;
  WizardForm.FinishedHeadingLabel.Font.Name := 'Bahnschrift';
  WizardForm.FinishedHeadingLabel.Font.Size := 20;
  WizardForm.PageNameLabel.Font.Name := 'Bahnschrift';
  WizardForm.PageNameLabel.Font.Size := 13;
  { headings sit on the petrol bar }
  WhiteText(WizardForm.WelcomeLabel1);
  WhiteText(WizardForm.FinishedHeadingLabel);
  WhiteText(WizardForm.PageNameLabel);
  WhiteText(WizardForm.PageDescriptionLabel);
  { the larger heading needs a taller line, in step with the text under it }
  WizardForm.PageNameLabel.Left := WizardForm.PageDescriptionLabel.Left;
  WizardForm.PageNameLabel.Top := ScaleY(6);
  WizardForm.PageNameLabel.Height := ScaleY(24);
  WizardForm.PageDescriptionLabel.Top := ScaleY(32);

  By := TNewStaticText.Create(WizardForm);
  By.Parent := WizardForm.WelcomePage;
  By.Caption := 'by Whobuiltdis';
  By.Left := WizardForm.WelcomeLabel1.Left;
  By.Top := WizardForm.WelcomePage.Height - By.Height - ScaleY(16);
  By.Anchors := [akLeft, akBottom];
end;
