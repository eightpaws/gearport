@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=amd64 -host_arch=amd64 >nul 2>nul
set RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc
set PATH=C:\Users\Greensneak\.cargo\bin;%PATH%
cd /d D:\work\gearport
cargo %*
