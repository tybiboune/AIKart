@echo off
rem Double-click this file to play AI Kart: it starts a small local web server and opens the game.
title AI Kart
chcp 65001 >nul
set "SERVER=%~dp0tools\serveur-local.py"

where py >nul 2>nul
if %errorlevel%==0 (
    py -3 "%SERVER%"
    goto :end
)
where python >nul 2>nul
if %errorlevel%==0 (
    python "%SERVER%"
    goto :end
)
echo.
echo   Python est necessaire pour lancer le jeu : https://www.python.org/downloads/
echo.
pause
:end
