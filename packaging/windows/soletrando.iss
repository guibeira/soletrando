[Setup]
AppId=dev.soletrando.desktop
AppName=Soletrando
AppVersion=0.1.0
DefaultDirName={localappdata}\Programs\Soletrando
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Soletrando-Windows-x64-Setup
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\soletrando.exe

[Files]
Source: "..\..\target\release\soletrando.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Soletrando"; Filename: "{app}\soletrando.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Soletrando"; Flags: dontcreatekey uninsdeletevalue
