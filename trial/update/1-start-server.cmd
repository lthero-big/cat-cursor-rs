@echo off
title DeskPaw update test server
echo Keep this window open while testing. Close it when done.
"%~dp0server\update-test-server.exe" "%~dp0server\files"
pause
