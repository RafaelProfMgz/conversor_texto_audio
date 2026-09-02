@echo off
REM Gera o narrar.exe para Windows. Rode este arquivo no Windows.
REM PyInstaller nao faz cross-compile: o .exe do Windows sai so no Windows.
setlocal
cd /d "%~dp0"

set PY=.venv\Scripts\python.exe

echo == preparando o ambiente
if not exist "%PY%" (
    where uv >nul 2>nul && (uv venv --python 3.13 .venv) || (python -m venv .venv)
)
where uv >nul 2>nul && (uv pip install -q --python "%PY%" -r requirements-build.txt) || ("%PY%" -m pip install -q -r requirements-build.txt)

echo == limpando build anterior
if exist build rmdir /s /q build
if exist dist rmdir /s /q dist

echo == empacotando
"%PY%" -m PyInstaller --noconfirm --clean narrar.spec
if errorlevel 1 goto erro

echo == montando as pastas de trabalho ao lado do executavel
mkdir dist\narrar\entrada 2>nul
mkdir dist\narrar\texto 2>nul
mkdir dist\narrar\saida 2>nul
mkdir dist\narrar\vozes 2>nul
xcopy /e /i /y config dist\narrar\config >nul 2>nul
for %%v in (vozes\*.onnx vozes\*.onnx.json) do (
    echo %%~nxv | find /i "faber" >nul || copy /y "%%v" dist\narrar\vozes\ >nul
)
copy /y README.md dist\narrar\ >nul 2>nul

echo.
echo pronto: dist\narrar\
echo   dist\narrar\narrar.exe       terminal
echo   dist\narrar\narrar-ui.exe    janela
goto fim

:erro
echo.
echo FALHOU no empacotamento. Leia o erro acima.
exit /b 1

:fim
endlocal
