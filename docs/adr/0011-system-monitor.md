# ADR-011 — Monitor de sistema real sin privilegios

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

La barra superior mostraba CPU 14%, GPU 6% y RAM 32% hardcodeados. El plan
original mencionaba `macmon` + `sysinfo`, pero `macmon` no está instalado y no
debe ser una dependencia obligatoria del usuario. Además, leer temperaturas SMC
en macOS requiere acceso privilegiado o binarios externos.

## Decisión

- **CPU y RAM:** `sysinfo` 0.40 en un `MonitorState` gestionado por Tauri, con
  refresco cada 1.2 s desde la UI.
- **GPU:** ejecutar `ioreg -r -d 1 -c AGXAccelerator` y parsear
  `"Device Utilization %"` y `"In use system memory"`; fallback a
  `IOAccelerator`. Cachear el resultado 2 s para no spawnear el proceso en cada
  poll.
- **Térmica:** `NSProcessInfo::thermalState` vía `objc2-foundation`
  (Nominal/Fair/Serious/Critical). No se consulta la temperatura SMC.
- **UI:** métricas en la barra superior, tooltip con detalle y filas reales en
  Ajustes → Motor.
- **Degradación:** si `sysinfo` falla o IOReg no devuelve datos, la UI muestra
  `—` y el resto sigue funcionando.

## Consecuencias

- Métricas reales sin permisos especiales ni dependencias externas instaladas.
- La GPU depende de la clave `Device Utilization %` de Apple Silicon; en otras
  plataformas o versiones futuras puede no estar disponible.
- La presión térmica no es una temperatura: es la señal que macOS expone a las
  apps. Para temperatura SMC haría falta privilegio o un helper firmado.
- `ioreg` se ejecuta cada 2 s; el coste es bajo pero no es un contador nativo.
- El primer poll de CPU puede ser 0 hasta completar una ventana de muestreo.

## Alternativas descartadas

- **`macmon` obligatorio:** excelente herramienta, pero instalar un binario
  externo complica el packaging y la notarización.
- **`powermetrics`:** requiere root y no es viable en una app de usuario.
- **Sensores SMC propios:** mucho código IOKit y riesgo de compatibilidad.
