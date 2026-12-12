# Tester Klythi

Page de test pour les testeurs externes : parcours guidé (Windows et macOS),
retours (bug, gêne, idée, captures) et onglet Suivi.

- En ligne : https://tester-klythi.netlify.app (Netlify, projet `tester-klythi`, ex `tester-murmur` jusqu'au 2026-12-12). La fonction `netlify/functions/api.mjs`
  sert `/api/*` et écrit dans Neon (projet `klythi-tests`, tables dans `schema.sql`).
- Variables d'environnement Netlify : `DATABASE_URL` (Neon) et `ADMIN_KEY`.
  L'onglet Suivi s'ouvre avec `?cle=<ADMIN_KEY>` dans l'adresse, retenu ensuite
  dans le navigateur.
- Déployer depuis ce dossier, sur le Mac (le hook du dépôt interdit npx) : `pnpm install --ignore-workspace && pnpm --package=netlify-cli dlx netlify deploy --prod --no-build --dir public --functions netlify/functions --site 656e2024-6080-486d-a13a-b3b235f03eb8` (après `netlify login` la première fois ; `--no-build` évite que le CLI propose une compilation Remix). Aucun secret dans ce dossier : la clé et la chaîne de connexion vivent dans Netlify.
