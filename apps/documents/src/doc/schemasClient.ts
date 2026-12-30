// Les schémas réseau du client, insérés en image dans un audit. Le dessin
// est celui de la rubrique Schéma réseau, le seul (src/schemaRendu.tsx : écran, export, document),
// rendu en PNG deux fois sa taille, en thème clair.
import { relire } from '../schema';
import { pngDuSchema as png } from '../schemaRendu';

/** Un schéma du client, tel que l'hôte le rend (`audit_client_schemas`). */
export interface SchemaClient {
  cle: string;
  nom: string;
  schema: unknown;
}

/** L'image PNG d'un schéma (octets), prête pour `saveImage`. */
export async function pngDuSchema(schema: unknown): Promise<ArrayBuffer> {
  return (await png(relire(schema))).arrayBuffer();
}
