package forge.ai;

import forge.StaticData;
import forge.token.TokenDb;
import forge.item.PaperToken;

/** Compare installed token rules, every edition printing, and unknown-host fallback choices. */
public final class TokenTrace extends AITest {
    private void trace() {
        initializeModel();
        TokenDb db = StaticData.instance().getAllTokens();
        for (var edition : StaticData.instance().getEditions()) {
            for (var group : edition.getTokens().asMap().entrySet()) {
                String id = group.getKey();
                for (int i = 1; i <= group.getValue().size(); i++) {
                    try {
                        PaperToken p = db.getToken(id, edition.getCode(), i);
                        String collector;
                        try {
                            collector = p.getCollectorNumber();
                        } catch (NullPointerException missingCollector) {
                            // The pinned reader passes null for unnumbered edition entries.
                            collector = "<unnumbered>";
                        }
                        System.out.println(String.join("\t", "TOKEN", id, p.getName(), p.getEdition(),
                                collector, p.getArtist(), Integer.toString(p.getArtIndex())));
                    } catch (RuntimeException e) {
                        if (!("wrong token name:" + id).equals(e.getMessage())) throw e;
                        System.out.println(String.join("\t", "INVALID", id, edition.getCode()));
                    }
                }
            }
        }
        for (var entry : db.getRules().entrySet()) {
            String id = entry.getKey();
            System.out.println(String.join("\t", "RULE", id, entry.getValue().getName()));
            System.out.println(String.join("\t", "FALLBACK", id, db.getToken(id, "ZZQ").getEdition()));
        }
    }
    public static void main(String[] args) {
        try {
            new TokenTrace().trace();
            System.exit(0);
        } catch (Throwable t) {
            t.printStackTrace();
            System.exit(1);
        }
    }
}
