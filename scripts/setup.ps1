# Fetches build dependencies into vendor/ (git-ignored):
#  - FFmpeg 8.1 LGPL shared dev build (headers, import libs, DLLs) from BtbN
#  - ONNX Runtime (Microsoft's build) and the YAMNet sound model, for voice clips
#  - libclang.dll for bindgen (from the official libclang wheel), so no system LLVM is needed
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$vendor = Join-Path $root 'vendor'
New-Item -ItemType Directory -Force $vendor | Out-Null

if (-not (Test-Path "$vendor\ffmpeg\lib\avcodec.lib")) {
    $zip = "$vendor\ffmpeg.zip"
    Invoke-WebRequest 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip' -OutFile $zip
    $tmp = "$vendor\ffmpeg-extract"
    Expand-Archive $zip $tmp -Force
    Move-Item (Get-ChildItem $tmp)[0].FullName "$vendor\ffmpeg"
    Remove-Item $zip, $tmp -Recurse -Force
}

if (-not (Test-Path "$vendor\libclang\libclang.dll")) {
    $whl = "$vendor\libclang.zip"
    Invoke-WebRequest 'https://files.pythonhosted.org/packages/0b/2d/3f480b1e1d31eb3d6de5e3ef641954e5c67430d5ac93b7fa7e07589576c7/libclang-18.1.1-py2.py3-none-win_amd64.whl' -OutFile $whl
    $tmp = "$vendor\libclang-extract"
    Expand-Archive $whl $tmp -Force
    New-Item -ItemType Directory -Force "$vendor\libclang" | Out-Null
    Copy-Item (Get-ChildItem $tmp -Recurse -Filter libclang.dll)[0].FullName "$vendor\libclang\"
    Remove-Item $whl, $tmp -Recurse -Force
}
# Pinned and checked: both end up in the installer.
function Get-Verified($url, $file, $sha256) {
    Invoke-WebRequest $url -OutFile $file
    if ((Get-FileHash $file).Hash -ne $sha256) { Remove-Item $file; throw "$url doesn't have the expected contents" }
}
$voice = "$vendor\voice"
New-Item -ItemType Directory -Force $voice | Out-Null
if (-not (Test-Path "$voice\onnxruntime.dll")) {
    $zip = "$vendor\onnxruntime.zip"
    Get-Verified 'https://github.com/microsoft/onnxruntime/releases/download/v1.30.1/onnxruntime-win-x64-1.30.1.zip' $zip '9e70d829a7c2014c6f6d2889cd3578733c2e5bbe919e186b5f2038d59176ab13'
    $tmp = "$vendor\onnxruntime-extract"
    Expand-Archive $zip $tmp -Force
    $src = (Get-ChildItem $tmp)[0].FullName
    Copy-Item "$src\LICENSE" "$voice\ONNXRUNTIME-LICENSE.txt"
    Copy-Item "$src\ThirdPartyNotices.txt" "$voice\ONNXRUNTIME-NOTICES.txt"
    Copy-Item "$src\lib\onnxruntime.dll" $voice
    Remove-Item $zip, $tmp -Recurse -Force
}
# A tf2onnx conversion. Its scores match Google's own code and weights to 1e-5.
if (-not (Test-Path "$voice\yamnet.onnx")) {
    Invoke-WebRequest 'https://raw.githubusercontent.com/tensorflow/models/master/LICENSE' -OutFile "$voice\YAMNET-LICENSE.txt"
    Get-Verified 'https://huggingface.co/zeropointnine/yamnet-onnx/resolve/ac2ca3bd45d12ec1f19f1144205ea529b4e9dedf/yamnet.onnx' "$voice\yamnet.onnx" '1510041dce24a2e9e84ec546807ac408ae496da6d1ed41bc3ccba649623f8e19'
}
Write-Host 'vendor/ ready. Copy vendor\ffmpeg\bin\*.dll next to built binaries to run them.'
