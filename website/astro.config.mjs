import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://samuelrubiodev.github.io',
  base: '/rustq',
  output: 'static',
  trailingSlash: 'always',
  build: {
    assets: '_astro',
  },
});
