# OCR local de un PDF con el motor de Windows (Windows.Media.Ocr),
# rasterizando sus páginas con Windows.Data.Pdf. Uso:
#   powershell -NoProfile -ExecutionPolicy Bypass -File ocr_pdf.ps1 <ruta.pdf> <max_paginas>
# Salida: una linea "PAGINAS=<n>" y, por pagina, "=== PAGINA <i> ===" y su texto.
param(
    [Parameter(Mandatory = $true)][string]$Ruta,
    [int]$MaxPaginas = 5
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Data.Pdf.PdfDocument, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Foundation, ContentType = WindowsRuntime]
$metodos = [System.WindowsRuntimeSystemExtensions].GetMethods()
$asTaskOp = ($metodos | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$asTaskAction = ($metodos | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' })[0]
function Await($op, $tipo) {
    $t = $asTaskOp.MakeGenericMethod($tipo).Invoke($null, @($op))
    $t.Wait(-1) | Out-Null
    $t.Result
}
function AwaitAction($accion) {
    $t = $asTaskAction.Invoke($null, @($accion))
    $t.Wait(-1) | Out-Null
}
$archivo = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($Ruta)) ([Windows.Storage.StorageFile])
$pdf = Await ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($archivo)) ([Windows.Data.Pdf.PdfDocument])
Write-Output "PAGINAS=$($pdf.PageCount)"
# Idioma del sistema si es español; si no, el primer reconocedor disponible.
$idioma = New-Object Windows.Globalization.Language 'es-ES'
$motor = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($idioma)
if ($motor -eq $null) {
    $motor = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}
if ($motor -eq $null) {
    Write-Output 'SIN_MOTOR_OCR'
    exit 0
}
$limite = [Math]::Min($MaxPaginas, $pdf.PageCount)
for ($i = 0; $i -lt $limite; $i++) {
    $pagina = $pdf.GetPage($i)
    $flujo = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
    $opciones = New-Object Windows.Data.Pdf.PdfPageRenderOptions
    $opciones.DestinationWidth = 1800
    AwaitAction ($pagina.RenderToStreamAsync($flujo, $opciones))
    $flujo.Seek(0)
    $decodificador = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($flujo)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap = Await ($decodificador.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $resultado = Await ($motor.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
    Write-Output "=== PAGINA $($i + 1) ==="
    Write-Output $resultado.Text
    $pagina.Dispose()
}
