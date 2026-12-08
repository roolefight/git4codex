import { z } from 'zod';

export const diffDocumentSchema = z.object({
  kind: z.literal('git-workbench-diff'),
  file: z.string(), repository: z.string(), staged: z.boolean(), commit: z.string().optional(), createdAt: z.string(),
  diff: z.object({ patch: z.string().max(8_000_000), binary: z.boolean(), canHunk: z.literal(false), version: z.string() }),
});
export type DiffDocument = z.infer<typeof diffDocumentSchema>;
