# ADR-008 — Tipos de voz e historial por voz

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

El producto pasa de dos editores separados (Crear y Diseñar) a una única
biblioteca de voces. Una voz puede ser **clonada** desde audio real o
**diseñada** con atributos. Cada voz debe poder mostrar todo lo generado con
ella y la unión de audios pasa a ser responsabilidad del proyecto/timeline.

## Decisión

- `VoiceKind`:
  - `cloned`: guarda `ref.wav`, transcripción, duración y consentimiento.
  - `designed`: guarda `preset` e `instruct`, sin audio de referencia.
- `VoiceProfile` añade `kind`, `instruct`, `preset` y convierte `path` en
  `Option<String>`.
- **Nueva voz** abre un wizard con elección explícita clonar/diseñar y nombre
  obligatorio en ambos casos.
- La biblioteca muestra un icono de micrófono para clonadas y de destellos para
  diseñadas; el metadato incluye el tipo.
- La generación usa automáticamente el perfil seleccionado:
  - clonada → `ref_audio` + `ref_text`;
  - diseñada → `instruct` y sin referencia.
- **Historial**:
  - el tab global se mantiene;
  - el editor de voz muestra una vista filtrada por `voice_id`;
  - cada segmento generado se guarda como un clip con `batch_id`, sin fusionar;
  - regenerar un segmento crea otro clip en el historial.
- **No hay merge dentro de la voz**. `audio::merge_wavs` se conserva para el
  mixer del proyecto (Slice 8+).
- Migración:
  - las voces sin `kind` se interpretan como `cloned`;
  - `path` string se deserializa como `Some(path)`;
  - el historial antiguo sigue en la vista global y se filtra por `voice_id`
    cuando existe.

## Consecuencias

- Desaparece el tab Diseñar y el estado `View` de la UI.
- La generación de una voz puede producir varios clips; el proyecto los colocará
  en el timeline.
- Los audios de voz generados ya no tienen un “final unido” hasta que se montan
  en un proyecto.
- El historial global puede crecer con clips de segmentos; el agrupado visual por
  `batch_id` queda pendiente.
- Los perfiles diseñados pueden repetirse/editarse sin audio de referencia.
- Los proyectos copiarán los assets a su propia carpeta, por lo que borrar una
  voz o un historial no romperá un proyecto.
