# Tester Klythi

Page de test pour les testeurs externes : parcours guidé (Windows et macOS),
retours (bug, gêne, idée, captures) et onglet Suivi.

- En ligne : https://tester-murmur.netlify.app (Netlify, projet `tester-murmur` : le sous-domaine et le projet Neon gardent l'ancien nom, l'adresse est déjà donnée aux testeurs). La fonction `netlify/functions/api.mjs`
  sert `/api/*` et écrit dans Neon (projet `murmur-tests`, tables dans `schema.sql`).
- Variables d'environnement Netlify : `DATABASE_URL` (Neon) et `ADMIN_KEY`.
  L'onglet Suivi s'ouvre avec `?cle=<ADMIN_KEY>` dans l'adresse, retenu ensuite
  dans le navigateur.
- Déployer depuis ce dossier, sur le Mac (le hook du dépôt interdit npx) : `pnpm dlx netlify-cli deploy --prod --site 656e2024-6080-486d-a13a-b3b235f03eb8`. Aucun secret dans ce dossier : la clé et la chaîne de connexion vivent dans Netlify.
