import { neon } from "@neondatabase/serverless";

const sql = neon(process.env.DATABASE_URL || process.env.NETLIFY_DATABASE_URL);
const CLE = process.env.ADMIN_KEY || "";
const TYPES = ["bug", "gene", "idee"];
const GRAV = ["bloquant", "genant", "mineur"];
const STATUTS = ["nouveau", "vu", "corrige", "ecarte"];
const MIMES = ["image/jpeg", "image/png", "image/webp"];

const json = (data, status = 200) =>
  new Response(JSON.stringify(data), { status, headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" } });
const txt = (v, max) => (typeof v === "string" ? v.trim().slice(0, max) : "");
const estAdmin = (req) => CLE.length >= 16 && req.headers.get("x-cle") === CLE;
const idOk = (v) => typeof v === "string" && /^[A-Za-z0-9-]{8,64}$/.test(v);

export default async (req) => {
  const url = new URL(req.url);
  const parts = url.pathname.replace(/^\/api\/?/, "").split("/").filter(Boolean);
  try {
    // Liste des retours, sans les images
    if (req.method === "GET" && parts[0] === "retours" && !parts[1]) {
      const rows = await sql`select r.id, r.testeur_id, r.prenom, r.type, r.gravite, r.titre, r.etape, r.systeme, r.machine, r.constat, r.attendu, r.refaire, r.statut, extract(epoch from r.cree)*1000 as cree,
        coalesce((select array_agg(c.id order by c.cree) from captures c where c.retour_id = r.id), '{}') as captures
        from retours r order by r.cree desc limit 500`;
      return json(rows);
    }
    // Nouveau retour
    if (req.method === "POST" && parts[0] === "retours") {
      const b = await req.json();
      if (b.site) return json({ ok: true }); // champ piège
      const r = {
        testeur_id: txt(b.testeur_id, 64), prenom: txt(b.prenom, 60), type: b.type, gravite: GRAV.includes(b.gravite) ? b.gravite : null,
        titre: txt(b.titre, 140), etape: txt(b.etape, 40) || null, systeme: b.systeme === "mac" ? "mac" : "win", machine: txt(b.machine, 120) || null,
        constat: txt(b.constat, 4000), attendu: txt(b.attendu, 2000) || null, refaire: txt(b.refaire, 2000) || null,
      };
      if (!idOk(r.testeur_id) || !r.prenom || !TYPES.includes(r.type) || !r.titre || !r.constat) return json({ erreur: "champs" }, 400);
      const caps = (Array.isArray(b.captures) ? b.captures : []).slice(0, 5).map((c) => {
        const m = /^data:(image\/(?:jpeg|png|webp));base64,([A-Za-z0-9+/=]+)$/.exec(c || "");
        return m && MIMES.includes(m[1]) ? { mime: m[1], data: Buffer.from(m[2], "base64") } : null;
      }).filter((c) => c && c.data.length <= 1_500_000);
      const [ins] = await sql`insert into retours (testeur_id, prenom, type, gravite, titre, etape, systeme, machine, constat, attendu, refaire)
        values (${r.testeur_id}, ${r.prenom}, ${r.type}, ${r.gravite}, ${r.titre}, ${r.etape}, ${r.systeme}, ${r.machine}, ${r.constat}, ${r.attendu}, ${r.refaire}) returning id`;
      for (const c of caps) await sql`insert into captures (retour_id, mime, data) values (${ins.id}, ${c.mime}, ${"\\x" + c.data.toString("hex")}::bytea)`;
      return json({ id: ins.id });
    }
    // Changement d'état, réservé à Sam
    if (req.method === "PATCH" && parts[0] === "retours" && idOk(parts[1])) {
      if (!estAdmin(req)) return json({ erreur: "interdit" }, 403);
      const b = await req.json();
      if (!STATUTS.includes(b.statut)) return json({ erreur: "statut" }, 400);
      await sql`update retours set statut = ${b.statut}, maj = now() where id = ${parts[1]}::uuid`;
      return json({ ok: true });
    }
    // Une capture
    if (req.method === "GET" && parts[0] === "capture" && idOk(parts[1])) {
      const [c] = await sql`select mime, encode(data, 'base64') as b64 from captures where id = ${parts[1]}::uuid`;
      if (!c) return new Response("Introuvable", { status: 404 });
      return new Response(Buffer.from(c.b64, "base64"), { headers: { "content-type": c.mime, "cache-control": "public, max-age=31536000, immutable" } });
    }
    // Avancement d'un testeur
    if (req.method === "GET" && parts[0] === "progression" && idOk(parts[1])) {
      const [p] = await sql`select etats, systeme, prenom from progression where testeur_id = ${parts[1]}`;
      return json(p || null);
    }
    if (req.method === "PUT" && parts[0] === "progression" && idOk(parts[1])) {
      const b = await req.json();
      const etats = {};
      for (const [k, v] of Object.entries(b.etats || {}).slice(0, 200)) if (/^[a-z0-9-]{2,40}$/.test(k) && ["ok", "ko", "na"].includes(v)) etats[k] = v;
      await sql`insert into progression (testeur_id, prenom, systeme, etats, maj) values (${parts[1]}, ${txt(b.prenom, 60) || null}, ${b.systeme === "mac" ? "mac" : "win"}, ${JSON.stringify(etats)}::jsonb, now())
        on conflict (testeur_id) do update set prenom = coalesce(excluded.prenom, progression.prenom), systeme = excluded.systeme, etats = excluded.etats, maj = now()`;
      return json({ ok: true });
    }
    // Vue de suivi, réservée à Sam
    if (req.method === "GET" && parts[0] === "suivi") {
      if (!estAdmin(req)) return json({ erreur: "interdit" }, 403);
      const rows = await sql`select testeur_id, prenom, systeme, etats, extract(epoch from maj)*1000 as maj from progression order by maj desc`;
      return json(rows);
    }
    return json({ erreur: "introuvable" }, 404);
  } catch (e) {
    console.error("api", e && e.message);
    return json({ erreur: "serveur" }, 500);
  }
};

export const config = { path: "/api/*" };
