@echo off
cd /d "%~dp0"
title Cat Cursor performance test
echo Running, about 1 minute. Please do not touch the mouse or keyboard.
if exist perf-log.txt del perf-log.txt
if exist cat-cursor-before.exe start "" /wait cat-cursor-before.exe --perf-log perf-log.txt --playback before
start "" /wait cat-cursor.exe --perf-log perf-log.txt --playback after
if exist perf-log.txt (explorer /select,"%~dp0perf-log.txt") else (echo Failed. No log was written.& pause)
