create table if not exists retours (
  id uuid primary key default gen_random_uuid(),
  testeur_id text not null,
  prenom text not null,
  type text not null check (type in ('bug','gene','idee')),
  gravite text,
  titre text not null,
  etape text,
  systeme text check (systeme in ('win','mac')),
  machine text,
  constat text not null,
  attendu text,
  refaire text,
  statut text not null default 'nouveau' check (statut in ('nouveau','vu','corrige','ecarte')),
  cree timestamptz not null default now(),
  maj timestamptz
);
create table if not exists captures (
  id uuid primary key default gen_random_uuid(),
  retour_id uuid not null references retours(id) on delete cascade,
  mime text not null,
  data bytea not null,
  cree timestamptz not null default now()
);
create index if not exists captures_retour on captures(retour_id);
create table if not exists progression (
  testeur_id text primary key,
  prenom text,
  systeme text,
  etats jsonb not null default '{}',
  maj timestamptz not null default now()
);
