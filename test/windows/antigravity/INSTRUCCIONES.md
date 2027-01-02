# Prueba de Backplane para Antigravity

Instrucciones para el agente de Antigravity. La persona te pasó el enlace a este archivo y quiere que hagas todo tú, en su Windows, sin abrir ventanas y sin preguntarle nada.

Qué es: un programa arranca una copia aparte de Backplane, le pide una placa a su agente (que usa la cuenta de Antigravity de esta computadora, con Gemini 4 Neon) y mide cuántos tokens gasta. No toca el Backplane instalado ni sus datos.

**Tú no diseñas la placa.** Solo descargas, corres el programa una vez, esperas y dices dónde quedó el resultado.

## 1. Descargar y descomprimir

En PowerShell:

```powershell
$d = "C:\prueba-backplane"
New-Item -ItemType Directory -Force $d | Out-Null
curl.exe -L --fail -o "$d\prueba.zip" "@ZIP@"
(Get-FileHash "$d\prueba.zip" -Algorithm SHA256).Hash
```

El resultado debe ser `@SHA@` (da igual mayúsculas o minúsculas). Si no lo es, bórralo, descárgalo una vez más y, si sigue distinto, detente y dilo.

```powershell
Expand-Archive "$d\prueba.zip" $d -Force
```

Si `C:\prueba-backplane` ya tenía una prueba corrida (existe `ya-corrio.txt`), usa otra carpeta, por ejemplo `C:\prueba-backplane-2`.

## 2. Revisar, sin gastar nada

```powershell
& "$d\Correr prueba.cmd" --revisar
```

Debe decir "Todo en su lugar". Si dice "NO SE PUDO", sigue lo que indica ese mensaje si puedes hacerlo sin la persona; si no, detente y cópiale el mensaje.

## 3. Correr la prueba, una sola vez

```powershell
Start-Process -WindowStyle Hidden -FilePath "$d\python\python.exe" -ArgumentList '-I','-X','utf8',"$d\prueba.py"
```

Sigue en segundo plano entre 5 y 20 minutos, con un tope de 45. Mira cómo va cada dos o tres minutos, no más seguido:

```powershell
Get-Content "$d\resultado\avance.txt" -Encoding utf8 -Tail 3
```

Termina cuando aparece una línea con `LISTO. Archivo para mandar:`.

- No la corras dos veces, aunque falle: cada corrida gasta la cuenta de la persona.
- No cambies, arregles ni completes nada de lo que haga: eso echaría a perder la medición.
- No uses la cuenta para nada más mientras corre.
- No subas el resultado a ningún lado.

## 4. Qué decirle a la persona

Que terminó, las dos últimas líneas de `avance.txt` y que el archivo que tiene que mandar es `C:\prueba-backplane\resultado.zip`. Si falló, lo mismo: el archivo sirve igual para saber por qué.
