@echo off
cd /d "%~dp0"
"%windir%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /optimize+ /target:winexe /win32icon:EMS.ico /out:EMS-Tracker.exe /r:System.Net.Http.dll /r:System.Security.dll /resource:phrase.png /lib:%windir%\Microsoft.NET\Framework64\v4.0.30319\WPF /r:WindowsBase.dll /r:PresentationCore.dll /r:PresentationFramework.dll /r:System.Xaml.dll /resource:Menu.xaml /resource:Hud.xaml /resource:repository.txt Tracker.cs UI.cs Updates.cs




