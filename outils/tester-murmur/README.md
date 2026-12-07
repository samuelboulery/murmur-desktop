# Tester murmur

Page de test pour les testeurs externes : parcours guidé (Windows et macOS),
retours (bug, gêne, idée, captures) et onglet Suivi.

- Hébergement : Netlify, projet `tester-murmur`. La fonction `netlify/functions/api.mjs`
  sert `/api/*` et écrit dans Neon (projet `murmur-tests`, tables dans `schema.sql`).
- Variables d'environnement Netlify : `DATABASE_URL` (Neon) et `ADMIN_KEY`.
  L'onglet Suivi s'ouvre avec `?cle=<ADMIN_KEY>` dans l'adresse, retenu ensuite
  dans le navigateur.
- Déployer depuis ce dossier : `npx netlify-cli deploy --prod --site <id du site>`.
