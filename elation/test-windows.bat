@echo off
rem Runs the mididash Rust tests on Windows, including the Elation preset checks
rem (src-tauri/src/preset_tests.rs: every preset in elation-station\mididash_settings loads).
rem Usage (from anywhere):  elation\test-windows.bat [extra cargo test args]
rem Presets folder: ELATION_PRESETS, or ..\elation-station\mididash_settings next to this repo.
rem Needs: Rust (rustup, MSVC toolchain), Visual Studio Build Tools with the C++ workload, Node.js.
rem Node: uses node on PATH, or the newest portable copy in %USERPROFILE%\tools\node-*-win-x64.

setlocal
set "ROOT=%~dp0.."

where node >nul 2>&1
if errorlevel 1 (
  for /d %%N in ("%USERPROFILE%\tools\node-*-win-x64") do set "NODEDIR=%%~fN"
)
if defined NODEDIR set "PATH=%NODEDIR%;%PATH%"
where node >nul 2>&1
if errorlevel 1 (
  echo ERROR: Node.js not found. Install it, or unzip the Windows x64 zip from nodejs.org into %USERPROFILE%\tools\
  exit /b 1
)

rem Finds Visual Studio (any edition, including Build Tools) with vswhere, which its installer always adds.
set "VCVARS="
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if exist "%VSWHERE%" for /f "usebackq delims=" %%I in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VCVARS=%%I\VC\Auxiliary\Build\vcvars64.bat"
if not defined VCVARS (
  echo ERROR: no Visual Studio install with vcvars64.bat found. Install Visual Studio Build Tools with the C++ workload.
  exit /b 1
)
call "%VCVARS%" >nul
where cargo >nul 2>&1
if errorlevel 1 (
  echo ERROR: cargo is not on PATH. Install Rust with rustup, then open a new shell.
  exit /b 1
)

cd /d "%ROOT%\src-tauri" || exit /b 1
cargo test %* || exit /b 1
echo TESTS PASSED
endlocal
