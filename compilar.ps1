# Compila el traductor y enseña el avance en la consola. Lo abre compilar.bat.
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding($false)
try { [Console]::OutputEncoding = $utf8 } catch { }

$nombre = 'mother12-traductor-bps'
$salida = Join-Path $PSScriptRoot "target\release\$nombre.exe"
# El programa se deja junto a este archivo.
$exe = Join-Path $PSScriptRoot "$nombre.exe"
$log = Join-Path $PSScriptRoot 'compilar_log.txt'
$memoria = Join-Path $PSScriptRoot 'target\tiempo_compilar.txt'
$version = ''
foreach ($l in [IO.File]::ReadAllLines((Join-Path $PSScriptRoot 'Cargo.toml'))) {
    if ($l -match '^version\s*=\s*"([^"]+)"') { $version = $Matches[1]; break }
}
$dinamica = -not [Console]::IsOutputRedirected

function Reloj([double]$s) {
    $n = [int][Math]::Max(0, [Math]::Floor($s))
    return '{0}:{1:00}' -f [int][Math]::Floor($n / 60), ($n % 60)
}
function Tecla {
    if ([Console]::IsInputRedirected) { return '' }
    while ([Console]::KeyAvailable) { [void][Console]::ReadKey($true) }
    return [string][Console]::ReadKey($true).KeyChar
}
function Salir([int]$codigo) {
    Write-Host ''
    Write-Host '  Pulsa una tecla para cerrar.' -ForegroundColor DarkGray
    [void](Tecla)
    exit $codigo
}
# Escribe un renglón entero en su sitio: trozos de (texto, color).
function Renglon([int]$y, [object[]]$trozos) {
    $libre = [Math]::Max(20, [Console]::WindowWidth - 1)
    [Console]::SetCursorPosition(0, $y)
    foreach ($t in $trozos) {
        $s = [string]$t[0]
        if ($s.Length -gt $libre) { $s = $s.Substring(0, $libre) }
        if ($s.Length -gt 0) { Write-Host $s -NoNewline -ForegroundColor $t[1] }
        $libre -= $s.Length
    }
    if ($libre -gt 0) { Write-Host (' ' * $libre) -NoNewline }
}

Write-Host ''
Write-Host "  Traductor de MOTHER 2  $version" -ForegroundColor White
Write-Host ''

$cargo = Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($cargo) { $cargo = $cargo.Source }
else {
    $otro = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo\bin\cargo.exe'
    if (Test-Path -LiteralPath $otro) { $cargo = $otro }
}
if (-not $cargo) {
    Write-Host '  No se encuentra Rust.' -ForegroundColor Red
    Write-Host '  Instálalo desde https://rustup.rs/ y vuelve a abrir compilar.bat.'
    Salir 1
}

# Windows no deja reemplazar el programa mientras está abierto.
function Abierto {
    foreach ($p in @(Get-Process -Name $nombre -ErrorAction SilentlyContinue)) {
        if ($p.Path -eq $exe -or $p.Path -eq $salida) { return $true }
    }
    return $false
}
if (Abierto) {
    Write-Host '  El traductor está abierto. Guarda la sesión y ciérralo: la compilación empezará sola.' -ForegroundColor Yellow
    while (Abierto) { Start-Sleep -Milliseconds 400 }
    Write-Host ''
}

# Lo que tardó el último paso la vez anterior, para estimar el avance.
$antes = 0.0
if (Test-Path -LiteralPath $memoria) {
    [void][double]::TryParse([IO.File]::ReadAllText($memoria).Trim(), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$antes)
}
$previsto = 90.0
if ($antes -gt 0) { $previsto = $antes }

$info = New-Object System.Diagnostics.ProcessStartInfo
$info.FileName = $cargo
$info.Arguments = 'build --release'
$info.WorkingDirectory = $PSScriptRoot
$info.UseShellExecute = $false
$info.RedirectStandardError = $true
$info.StandardErrorEncoding = $utf8
$info.EnvironmentVariables['CARGO_TERM_COLOR'] = 'never'
$info.EnvironmentVariables['CARGO_TERM_PROGRESS_WHEN'] = 'always'
$info.EnvironmentVariables['CARGO_TERM_PROGRESS_WIDTH'] = '100'

$alto = 9
$arriba = 0
if ($dinamica) {
    Write-Host ("`n" * ($alto - 1))
    $arriba = [Math]::Max(0, [Console]::CursorTop - $alto)
    [Console]::CursorVisible = $false
}

$reloj = [Diagnostics.Stopwatch]::StartNew()
$registro = New-Object System.Collections.Generic.List[string]
$ultimos = New-Object System.Collections.Generic.List[string]
$hechos = 0; $total = 0; $inicio = -1; $final = -1.0; $avisos = 0
$estado = 'Preparando'
$pct = 0.0; $giro = 0; $proxima = 0
$rueda = '|', '/', '-', '\'

$proc = New-Object System.Diagnostics.Process
$proc.StartInfo = $info
$bien = $false
try {
    [void]$proc.Start()
    # No sirve ReadLine: cargo acaba sus avisos en CR y se quedaría esperando la letra siguiente.
    $trozo = New-Object char[] 4096
    $resto = ''
    $lineas = New-Object System.Collections.Generic.Queue[string]
    $lectura = $proc.StandardError.ReadAsync($trozo, 0, $trozo.Length)
    $quedan = $true
    while ($quedan) {
        while ($quedan -and $lectura.IsCompleted) {
            $leidas = $lectura.Result
            if ($leidas -le 0) {
                $quedan = $false
                if ($resto -ne '') { $lineas.Enqueue($resto) }
                break
            }
            $partes = ($resto + (New-Object string ($trozo, 0, $leidas))) -split "[\r\n]"
            for ($i = 0; $i -lt $partes.Length - 1; $i++) { $lineas.Enqueue($partes[$i]) }
            $resto = $partes[$partes.Length - 1]
            $lectura = $proc.StandardError.ReadAsync($trozo, 0, $trozo.Length)
        }
        while ($lineas.Count -gt 0) {
            $linea = $lineas.Dequeue()
            $linea = ($linea -replace '\x1b\[[0-9;]*[A-Za-z]', '').TrimEnd()
            if ($linea -match '^\s*Building \[[^\]]*\]\s+(\d+)/(\d+)(.*)$') {
                $hechos = [int]$Matches[1]; $total = [int]$Matches[2]; $activas = $Matches[3]
                if ($inicio -lt 0) { $inicio = $hechos }
                # El programa en sí solo empieza cuando ya están todas las piezas.
                if ($final -ge 0 -or $activas -match ([regex]::Escape($nombre) + '\(bin\)')) {
                    $estado = 'Creando el programa'
                    if ($final -lt 0) { $final = $reloj.Elapsed.TotalSeconds }
                } else { $estado = 'Compilando piezas' }
                continue
            }
            if ($linea -match '^\s*(Downloading|Updating|Fetch) .*\[') { continue }
            if ($linea.Trim() -eq '') { continue }
            $registro.Add($linea)
            if ($linea -match '^\s*Compiling (\S+) v?(\S+)') {
                $ultimos.Add("$($Matches[1]) $($Matches[2])")
                if (-not $dinamica) { Write-Host "  $($Matches[1])" }
            }
            elseif ($linea -match '^\s*(Updating|Downloading|Downloaded|Locking)') { $estado = 'Descargando piezas' }
            elseif ($linea -match '^\s*Blocking') { $estado = 'Esperando a otra compilación abierta' }
            elseif ($linea -match '^warning') { $avisos++ }
        }
        $t = $reloj.Elapsed.TotalSeconds
        if ($dinamica -and $reloj.ElapsedMilliseconds -ge $proxima) {
            $proxima = $reloj.ElapsedMilliseconds + 120
            # Las piezas se cuentan; el último paso no informa de su avance y se estima por tiempo.
            if ($total -gt 0) {
                $piezas = $total - 1 - $inicio
                $parte = 0.04
                if ($piezas -gt 5) { $parte = 0.6 }
                $f = 1.0
                if ($piezas -gt 0) { $f = [Math]::Min(1.0, ($hechos - $inicio) / $piezas) }
                $v = $parte * $f
                if ($final -ge 0) {
                    $r = ($t - $final) / $previsto
                    if ($r -lt 1) { $r = 0.95 * $r } else { $r = 0.95 + 0.04 * (1 - [Math]::Exp(1 - $r)) }
                    $v = $parte + (1 - $parte) * $r
                }
                $pct = [Math]::Max($pct, $v)
            }
            $ancho = [Math]::Max(10, [Math]::Min(50, [Console]::WindowWidth - 14))
            $lleno = [int][Math]::Floor($ancho * $pct)
            $n = [int][Math]::Floor(100 * $pct)
            $giro = ($giro + 1) % 4
            Renglon $arriba @(@("  $($rueda[$giro]) ", 'Cyan'), @($estado, 'White'))
            Renglon ($arriba + 2) @(@('  ', 'Gray'), @(([string][char]0x2588 * $lleno), 'Green'), @(([string][char]0x2591 * ($ancho - $lleno)), 'DarkGray'), @(('  {0,3} %' -f $n), 'White'))
            $d = "  Tiempo $(Reloj $t)"
            if ($total -gt 0) { $paso = [Math]::Min($hechos + 1, $total)
                if ($final -ge 0) { $paso = $total }
                $d += "   Paso $paso de $total" }
            if ($final -ge 0 -and $antes -gt 0) {
                $falta = $final + $antes - $t
                if ($falta -gt 1) { $d += "   Faltan unos $(Reloj $falta)" } else { $d += '   Casi está' }
            }
            Renglon ($arriba + 3) @(, @($d, 'Gray'))
            for ($i = 0; $i -lt 3; $i++) {
                $k = $ultimos.Count - 3 + $i
                if ($ultimos.Count -lt 3) { $k = $i }
                $s = ''
                if ($k -ge 0 -and $k -lt $ultimos.Count) { $s = "  $($ultimos[$k])" }
                Renglon ($arriba + 5 + $i) @(, @($s, 'DarkGray'))
            }
            try { [Console]::Title = "$n % - Traductor de MOTHER 2" } catch { }
        }
        if ($quedan -and -not $lectura.IsCompleted) { Start-Sleep -Milliseconds 30 }
    }
    $proc.WaitForExit()
    $bien = $proc.ExitCode -eq 0
}
finally {
    # Con Ctrl+C no se deja cargo trabajando por detrás.
    try { if (-not $proc.HasExited) { $proc.Kill() } } catch { }
    if ($dinamica) { [Console]::CursorVisible = $true }
    [IO.File]::WriteAllLines($log, $registro.ToArray(), $utf8)
}

$copia = ''
if ($bien) {
    try {
        Copy-Item -LiteralPath $salida -Destination $exe -Force
        # Autoguardado y archivos recientes de cuando el programa se abría desde target\release.
        $datos = Join-Path $PSScriptRoot 'traductor_datos'
        $viejos = Join-Path $PSScriptRoot 'target\release\traductor_datos'
        if ((Test-Path -LiteralPath $viejos) -and -not (Test-Path -LiteralPath $datos)) {
            Copy-Item -LiteralPath $viejos -Destination $datos -Recurse
        }
    } catch { $copia = $_.Exception.Message }
}

$t = $reloj.Elapsed.TotalSeconds
if ($dinamica) {
    $ancho = [Math]::Max(10, [Math]::Min(50, [Console]::WindowWidth - 14))
    for ($i = 0; $i -lt $alto; $i++) { Renglon ($arriba + $i) @(, @('', 'Gray')) }
    if ($bien) {
        Renglon ($arriba + 2) @(@('  ', 'Gray'), @(([string][char]0x2588 * $ancho), 'Green'), @('  100 %', 'White'))
        [Console]::SetCursorPosition(0, $arriba)
        Write-Host "  Listo en $(Reloj $t)" -ForegroundColor Green
        [Console]::SetCursorPosition(0, $arriba + 4)
    } else { [Console]::SetCursorPosition(0, $arriba) }
}
if ($bien) {
    try { [Console]::Title = 'Listo - Traductor de MOTHER 2' } catch { }
    # Solo cuenta si de verdad se ha compilado: sin cambios, cargo termina al momento.
    if ($final -ge 0 -and $ultimos.Count -gt 0) {
        [IO.File]::WriteAllText($memoria, ($t - $final).ToString('0.0', [Globalization.CultureInfo]::InvariantCulture))
    }
    if ($ultimos.Count -eq 0) { Write-Host '  No había cambios: el programa ya estaba al día.' }
    if ($avisos -gt 0) { Write-Host '  Hubo avisos sin importancia; están en compilar_log.txt.' -ForegroundColor DarkGray }
    if ($copia -ne '') {
        Write-Host "  Compilado, pero no se ha podido copiar a esta carpeta: $copia" -ForegroundColor Yellow
        Write-Host "  El programa está en target\release\$nombre.exe"
        Salir 1
    }
    Write-Host "  Programa: $nombre.exe, en esta misma carpeta"
    Write-Host ''
    Write-Host '  Pulsa A para abrirlo, u otra tecla para cerrar.' -ForegroundColor Cyan
    if ((Tecla) -eq 'a') { Start-Process -FilePath $exe -WorkingDirectory $PSScriptRoot }
    exit 0
}

try { [Console]::Title = 'Error - Traductor de MOTHER 2' } catch { }
Write-Host "  No se ha podido compilar ($(Reloj $t))" -ForegroundColor Red
Write-Host ''
$todo = $registro -join "`n"
if ($todo -match 'os error 5\)|os error 32\)') {
    Write-Host '  Windows no deja reemplazar el programa. Cierra el traductor y vuelve a intentarlo.' -ForegroundColor Yellow
    Write-Host ''
}
elseif ($todo -match 'failed to download|Could not resolve host|network') {
    Write-Host '  No se han podido descargar las piezas. Revisa la conexión a internet.' -ForegroundColor Yellow
    Write-Host ''
}
$desde = 0
while ($desde -lt $registro.Count -and $registro[$desde] -notmatch '^\s*error') { $desde++ }
if ($desde -ge $registro.Count) { $desde = [Math]::Max(0, $registro.Count - 25) }
for ($i = $desde; $i -lt [Math]::Min($registro.Count, $desde + 25); $i++) { Write-Host "  $($registro[$i])" }
Write-Host ''
Write-Host '  El registro completo está en compilar_log.txt. Si no sabes qué es, pásame ese archivo.'
Salir 1
