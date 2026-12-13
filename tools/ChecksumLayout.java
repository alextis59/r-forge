import forge.card.CardStateName;
import forge.card.CardRarity;
import forge.card.CardType;
import forge.card.ColorSet;
import forge.card.GamePieceType;
import forge.card.mana.ManaCost;
import forge.card.mana.ManaCostShard;
import forge.game.GameType;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import forge.util.Localizer;

/** Emits the wire ordinals and default kinds used by the pinned release. */
public final class ChecksumLayout {
    private static String defaultKind(Object value) {
        if (value == null) return "null";
        if (value.equals(false)) return "false";
        if (value.equals(0)) return "zero";
        if (value.equals(0f)) return "float-zero";
        if (value.equals("")) return "empty";
        if (value == ColorSet.C) return "colorless";
        if (value == CardType.EMPTY) return "empty-type";
        if (value == ManaCost.NO_COST) return "no-cost";
        if (value.getClass().getName().equals("forge.game.keyword.KeywordCollectionView")) {
            return "empty-keywords";
        }
        throw new AssertionError("unrecognized property default: " + value.getClass());
    }

    public static void main(String[] args) {
        Localizer.getInstance().initialize("en-US", args[0]);
        System.out.println("# Forge 2.0.16 checksum ordinals and defaults");
        for (var property : TrackableProperty.values()) {
            System.out.printf("P\t%s\t%s%n", property.name(), defaultKind(property.getDefaultValue()));
        }
        for (var type : new Class<?>[] {CardStateName.class, GameType.class, PhaseType.class,
                ZoneType.class, GamePieceType.class, ColorSet.class, CardType.CoreType.class,
                CardType.Supertype.class, ManaCostShard.class, CardRarity.class,
                CounterEnumType.class, Keyword.class}) {
            for (var constant : type.getEnumConstants()) {
                System.out.printf("E\t%s\t%s%n", type.getName(), ((Enum<?>) constant).name());
            }
        }
    }
}
