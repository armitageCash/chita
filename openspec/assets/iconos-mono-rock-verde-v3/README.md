# Iconos PWA — Mono Rock (versión 3)

Variación final: gorra rockera gris oscura con remaches, contorno exterior verde lima, ambos ojos abiertos y sonrisa amplia con dientes visibles.

## Contenido

- `icons/icon-72.png` a `icons/icon-512.png`: iconos PWA cuadrados y opacos.
- `icons/icon-1024.png`: archivo maestro de alta resolución.
- `icons/icon-maskable-192.png` y `icons/icon-maskable-512.png`: versiones con margen de seguridad adicional para iconos adaptables de Android.
- `icons/apple-touch-icon.png`: icono de 180 × 180 para iPhone y iPad.
- `icons/favicon-16.png`, `favicon-32.png` y `favicon-48.png`: iconos para la pestaña del navegador.
- `manifest.webmanifest`: manifiesto de ejemplo con todos los iconos declarados.
- `vista-previa.png`: lámina visual del paquete.

## Instalación

Copia la carpeta `icons` y el archivo `manifest.webmanifest` a la carpeta pública de tu proyecto. Añade esto dentro de `<head>`:

```html
<link rel="manifest" href="/manifest.webmanifest" />
<meta name="theme-color" content="#181818" />
<link rel="apple-touch-icon" sizes="180x180" href="/icons/apple-touch-icon.png" />
<link rel="icon" type="image/png" sizes="32x32" href="/icons/favicon-32.png" />
<link rel="icon" type="image/png" sizes="16x16" href="/icons/favicon-16.png" />
```

El nombre **Mono Rock** es provisional. Sustituye `name`, `short_name` y `description` en `manifest.webmanifest` por los datos reales de tu aplicación. No hace falta modificar los iconos.

Los archivos `maskable` llevan más margen a propósito para proteger la gorra, las orejas, el contorno verde y la barbilla cuando Android aplique máscaras circulares o redondeadas.
