; Uppsetningarforrit ReelNotes fyrir Windows (Inno Setup 6).
; Smíðað með packaging\build-installer.ps1, sem býr til dist\ReelNotes-Setup.exe.
;
; Uppsetning á margar tölvur í einu (t.d. 10-15 tölvur á vinnustað):
;   ReelNotes-Setup.exe /SILENT /MAPPA="\\netthjonn\Myndbond"
; /MAPPA er valfrjálst; án þess velur hver notandi möppu í forritinu sjálfu.

#define AppName "ReelNotes"
#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\ReelNotes-Windows"
#endif

[Setup]
AppId={{6E0C8A51-3F2B-4B8E-9C47-52A1D7F0B3E4}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=ReelNotes
DefaultDirName={autopf}\ReelNotes
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Engin stjórnandaréttindi þarf: sett upp fyrir notandann. Tölvudeild getur
; valið „fyrir alla notendur“ í glugganum sem birtist.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=ReelNotes-Setup
SetupIconFile=rynir.ico
UninstallDisplayIcon={app}\rynir.ico
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
; Inno Setup fylgir ekki íslenska; helstu textarnir eru þýddir hér fyrir neðan.
Name: "is"; MessagesFile: "compiler:Default.isl"

[Messages]
SetupAppTitle=Uppsetning
SetupWindowTitle=Uppsetning – %1
ButtonBack=< &Til baka
ButtonNext=&Áfram >
ButtonInstall=&Setja upp
ButtonOK=Í lagi
ButtonCancel=Hætta við
ButtonYes=&Já
ButtonNo=&Nei
ButtonFinish=&Ljúka
ButtonBrowse=&Velja...
ButtonWizardBrowse=V&elja...
ExitSetupTitle=Hætta uppsetningu
ExitSetupMessage=Uppsetningu er ekki lokið. Ef þú hættir núna verður forritið ekki sett upp.%n%nÞú getur keyrt uppsetninguna aftur síðar.%n%nHætta uppsetningu?
PrivilegesRequiredOverrideTitle=Veldu hvernig á að setja upp
PrivilegesRequiredOverrideInstruction=Veldu fyrir hverja
PrivilegesRequiredOverrideText1=%1 má setja upp fyrir alla notendur (þarf stjórnandaréttindi) eða aðeins fyrir þig.
PrivilegesRequiredOverrideText2=%1 má setja upp aðeins fyrir þig eða fyrir alla notendur (þarf stjórnandaréttindi).
PrivilegesRequiredOverrideAllUsers=Fyrir &alla notendur
PrivilegesRequiredOverrideAllUsersRecommended=Fyrir &alla notendur (mælt með)
PrivilegesRequiredOverrideCurrentUser=Aðeins fyrir &mig
PrivilegesRequiredOverrideCurrentUserRecommended=Aðeins fyrir &mig (mælt með)
WelcomeLabel1=Velkomin í uppsetningu [name]
WelcomeLabel2=Þetta setur [name/ver] upp á tölvunni.%n%nGott er að loka öðrum forritum áður en haldið er áfram.
WizardSelectDir=Veldu staðsetningu
SelectDirDesc=Hvar á að setja [name] upp?
SelectDirLabel3=[name] verður sett upp í eftirfarandi möppu.
SelectDirBrowseLabel=Smelltu á Áfram til að halda áfram, eða á Velja til að velja aðra möppu.
DiskSpaceGBLabel=Það þarf að minnsta kosti [gb] GB af lausu plássi.
DiskSpaceMBLabel=Það þarf að minnsta kosti [mb] MB af lausu plássi.
WizardSelectTasks=Veldu aukaverk
SelectTasksDesc=Hvað fleira á að gera?
SelectTasksLabel2=Veldu það sem uppsetningin á að gera aukalega og smelltu svo á Áfram.
WizardReady=Tilbúið til uppsetningar
ReadyLabel1=Allt er tilbúið til að setja [name] upp.
ReadyLabel2a=Smelltu á Setja upp til að halda áfram, eða á Til baka til að breyta.
ReadyLabel2b=Smelltu á Setja upp til að halda áfram.
ReadyMemoDir=Staðsetning:
ReadyMemoTasks=Aukaverk:
WizardPreparing=Undirbý uppsetningu
PreparingDesc=Undirbý uppsetningu [name].
ApplicationsFound=Eftirfarandi forrit nota skrár sem uppsetningin þarf að uppfæra. Mælt er með að leyfa uppsetningunni að loka þeim.
ApplicationsFound2=Eftirfarandi forrit nota skrár sem uppsetningin þarf að uppfæra. Mælt er með að leyfa uppsetningunni að loka þeim. Þau verða opnuð aftur á eftir.
CloseApplications=&Loka forritunum sjálfkrafa
DontCloseApplications=&Ekki loka forritunum
WizardInstalling=Set upp
InstallingLabel=Augnablik á meðan [name] er sett upp.
FinishedHeadingLabel=Uppsetningu [name] er lokið
FinishedLabelNoIcons=[name] hefur verið sett upp á tölvunni.
FinishedLabel=[name] hefur verið sett upp á tölvunni. Forritið má opna með flýtileiðunum sem voru búnar til.
ClickFinish=Smelltu á Ljúka til að loka uppsetningunni.
RunEntryExec=Opna %1
StatusClosingApplications=Loka forritum...
StatusCreateDirs=Bý til möppur...
StatusExtractFiles=Afrita skrár...
StatusCreateIcons=Bý til flýtileiðir...
StatusSavingUninstall=Vista upplýsingar til að fjarlægja...
StatusRollback=Afturkalla breytingar...
ConfirmUninstall=Viltu fjarlægja %1 og allt sem því fylgir?
UninstallStatusLabel=Augnablik á meðan %1 er fjarlægt.
UninstalledAll=%1 var fjarlægt.
UninstallAppTitle=Fjarlægja
UninstallAppFullTitle=Fjarlægja %1
WizardUninstalling=Fjarlægi
StatusUninstalling=Fjarlægi %1...

[Tasks]
Name: "desktopicon"; Description: "Búa til flýtileið á skjáborði"; GroupDescription: "Flýtileiðir:"

[Files]
Source: "{#SourceDir}\ReelNotes.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LESTU-MIG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "rynir.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\ReelNotes.exe"; IconFilename: "{app}\rynir.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\ReelNotes.exe"; IconFilename: "{app}\rynir.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\ReelNotes.exe"; Description: "Opna ReelNotes"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\sameiginleg-mappa.txt"

[Code]
var
  FolderPage: TInputQueryWizardPage;

function FolderFromCommandLine(): String;
begin
  Result := ExpandConstant('{param:MAPPA|}');
end;

procedure InitializeWizard();
begin
  // Venjulegt textasvæði (ekki möppuval) svo það megi vera tómt.
  FolderPage := CreateInputQueryPage(wpSelectDir,
    'Sameiginleg myndbandamappa',
    'Hvar eru myndböndin geymd á netþjóninum?',
    'Má sleppa. Ef mappan er gefin upp hér opnar ReelNotes hana sjálfkrafa fyrir alla notendur ' +
    'þessarar tölvu. Annars velur hver og einn möppu með „Mappa…“ í forritinu.');
  FolderPage.Add('Mappa (t.d. \\netthjonn\Myndbond):', False);
  FolderPage.Values[0] := FolderFromCommandLine();
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  // Tómt svæði er í lagi; ekki krefjast þess að mappan sé til.
  Result := True;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Folder: String;
begin
  if CurStep = ssPostInstall then
  begin
    Folder := Trim(FolderPage.Values[0]);
    if Folder = '' then
      Folder := Trim(FolderFromCommandLine());
    if Folder <> '' then
      SaveStringToFile(ExpandConstant('{app}\sameiginleg-mappa.txt'), Folder, False);
  end;
end;
