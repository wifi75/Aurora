-- Messaggi dell'autore, formato 2 (Aurora 1.5.3): testo firmato con la chiave Ed25519 dell'autore, destinatari per lingua, ritiro rapido e
-- registro delle operazioni. Solo aggiunte (colonne con valore di fabbrica e una tabella nuova): le versioni di Aurora gia' installate
-- continuano a leggere le colonne di sempre. Va eseguita PRIMA del deploy del Worker che la usa:
--   npx wrangler d1 execute aurora-rapporti --remote --file migrations/0007_messaggi_firmati.sql
ALTER TABLE messaggi ADD COLUMN firmato TEXT NOT NULL DEFAULT '';
ALTER TABLE messaggi ADD COLUMN firma TEXT NOT NULL DEFAULT '';
-- lingue dei destinatari (JSON, es. ["it"]) e lingue escluse («il resto», es. ["it","fr"]); vuoto = a tutti
ALTER TABLE messaggi ADD COLUMN lingue TEXT NOT NULL DEFAULT '';
ALTER TABLE messaggi ADD COLUMN escludi TEXT NOT NULL DEFAULT '';
-- ritirato (ISO): non si mostra piu', ma resta nell'elenco e nel registro
ALTER TABLE messaggi ADD COLUMN ritirato TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS messaggi_registro (
  quando TEXT NOT NULL,
  azione TEXT NOT NULL,
  messaggio TEXT NOT NULL,
  dettaglio TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS messaggi_registro_quando ON messaggi_registro (quando);
