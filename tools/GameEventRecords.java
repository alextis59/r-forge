package forge.gamemodes.net;

import com.google.common.collect.HashMultimap;
import com.google.common.collect.Multimap;
import forge.ai.simulation.SimulationTest;
import forge.game.Game;
import forge.game.GameEntityView;
import forge.game.card.CardView;
import forge.game.card.CounterEnumType;
import forge.game.card.CounterType;
import forge.game.event.GameEvent;
import forge.game.event.GameEventSubgameEnd;
import forge.game.event.GameEventSubgameStart;
import forge.game.player.PlayerView;
import forge.game.spellability.SpellAbilityView;
import forge.game.spellability.StackItemView;
import forge.game.zone.ZoneType;
import forge.game.zone.ZoneView;
import forge.trackable.TrackableCollection;
import forge.trackable.TrackableProperty;
import forge.trackable.TrackableTypes;
import forge.trackable.Tracker;
import forge.util.collect.FCollection;
import java.io.ObjectStreamClass;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.RecordComponent;
import java.lang.reflect.Type;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.EnumSet;
import java.util.HashMap;
import java.util.HexFormat;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.jar.JarFile;
import java.util.stream.Collectors;

/** Reflect the pinned event declarations and exercise their original transport. */
public final class GameEventRecords extends SimulationTest {
    private Game game;
    private PlayerView player;
    private CardView card;
    private SpellAbilityView spell;
    private StackItemView stackItem;

    private void start() {
        initializeModel();
        game = initAndCreateGame();
        player = game.getPlayers().getFirst().getView();
        var host = addCardToZone("Lightning Bolt", game.getPlayers().getFirst(), ZoneType.Hand);
        spell = host.getFirstSpellAbility().getView();
        card = host.getView();
        stackItem = new StackItemView(71, game.getTracker());
        stackItem.set(TrackableProperty.SourceCard, card);
        game.getTracker().putObj(TrackableTypes.PlayerViewType, player.getId(), player);
        game.getTracker().putObj(TrackableTypes.CardViewType, card.getId(), card);
    }

    private static List<Class<?>> events() throws Exception {
        Path jar = Path.of(GameEvent.class.getProtectionDomain().getCodeSource().getLocation().toURI());
        List<Class<?>> events = new ArrayList<>();
        try (JarFile release = new JarFile(jar.toFile())) {
            for (String filename : release.stream().map(entry -> entry.getName())
                    .filter(name -> name.startsWith("forge/game/event/GameEvent")
                            && !name.contains("$") && name.endsWith(".class")).sorted().toList()) {
                Class<?> cls = Class.forName(filename.substring(0, filename.length() - 6).replace('/', '.'));
                if (cls == GameEvent.class || cls == GameEventSubgameStart.class
                        || cls == GameEventSubgameEnd.class) continue;
                if (!GameEvent.class.isAssignableFrom(cls) || !cls.isRecord()) {
                    throw new AssertionError("Expected a concrete event record: " + cls.getName());
                }
                events.add(cls);
            }
        }
        return events;
    }

    private GameEvent event(Class<?> type) throws Exception {
        RecordComponent[] fields = type.getRecordComponents();
        Class<?>[] params = Arrays.stream(fields).map(RecordComponent::getType).toArray(Class<?>[]::new);
        Object[] values = new Object[fields.length];
        for (int i = 0; i < fields.length; i++) {
            values[i] = sample(fields[i].getGenericType(), i);
        }
        return (GameEvent) type.getConstructor(params).newInstance(values);
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    private Object sample(Type type, int seed) {
        if (type instanceof ParameterizedType generic) {
            Type[] args = generic.getActualTypeArguments();
            if (generic.getRawType() == Map.class) {
                var map = new HashMap<>();
                map.put(sample(args[0], seed), sample(args[1], seed + 1));
                return map;
            }
            if (generic.getRawType() == Multimap.class) {
                var map = HashMultimap.create();
                map.put(sample(args[0], seed), sample(args[1], seed + 1));
                return map;
            }
            Object member = sample(args[0], seed + 1);
            if (generic.getRawType() == Set.class) return EnumSet.of((Enum) member);
            if (generic.getRawType() == FCollection.class) return new FCollection<>(List.of(member));
            if (generic.getRawType() == Iterable.class) {
                TrackableCollection collection = new TrackableCollection();
                collection.add(member);
                return collection;
            }
            if (generic.getRawType() == List.class || generic.getRawType() == Collection.class) {
                return new ArrayList<>(List.of(member, sample(args[0], seed + 2)));
            }
        }
        Class<?> cls = (Class<?>) type;
        if (cls == int.class || cls == Integer.class) return 7 + seed * 101;
        if (cls == boolean.class) return seed % 2 == 0;
        if (cls == String.class) return "Move " + seed + " 🌲";
        if (cls.isEnum()) {
            Object[] constants = cls.getEnumConstants();
            return constants[seed % constants.length];
        }
        if (cls == CounterType.class) return CounterEnumType.P1P1;
        if (cls == CardView.class) return card;
        if (cls == PlayerView.class || cls == GameEntityView.class) return player;
        if (cls == SpellAbilityView.class) return spell;
        if (cls == StackItemView.class) return stackItem;
        if (cls == ZoneView.class) return new ZoneView(player, seed % 2 == 0 ? ZoneType.Hand : ZoneType.Battlefield);
        throw new AssertionError("No non-null wire fixture value for " + type);
    }

    private static String value(Object object) throws Exception {
        if (object instanceof CardView cv) {
            return "Card(" + cv.getId() + "," + cv.getName() + "," + cv.getCurrentState().getImageKey() + ")";
        }
        if (object instanceof PlayerView pv) return "Player(" + pv.getId() + ")";
        if (object instanceof SpellAbilityView sa) return "Ability(" + sa.getId() + "," + value(sa.getHostCard()) + ")";
        if (object instanceof StackItemView si) return "Stack(" + si.getId() + "," + value(si.getSourceCard()) + ")";
        if (object instanceof Multimap<?, ?> map) return value(map.asMap());
        if (object instanceof Map<?, ?> map) {
            var rows = new ArrayList<String>();
            for (var entry : map.entrySet()) rows.add(value(entry.getKey()) + "=" + value(entry.getValue()));
            rows.sort(String::compareTo);
            return rows.toString();
        }
        if (object instanceof Iterable<?> collection) {
            var rows = new ArrayList<String>();
            for (Object item : collection) rows.add(value(item));
            if (object instanceof Set<?>) rows.sort(String::compareTo);
            return rows.toString();
        }
        if (object != null && object.getClass().isRecord()) {
            var rows = new ArrayList<String>();
            for (var field : object.getClass().getRecordComponents()) {
                rows.add(field.getName() + "=" + value(field.getAccessor().invoke(object)));
            }
            return object.getClass().getName() + rows;
        }
        return String.valueOf(object);
    }

    public static void main(String[] args) throws Exception {
        List<Class<?>> types = events();
        if (args[0].equals("schema")) {
            for (var type : types) {
                var fields = Arrays.stream(ObjectStreamClass.lookup(type).getFields())
                        .map(field -> field.getTypeCode() + ":" + field.getName()).collect(Collectors.joining(" "));
                System.out.println(type.getName() + "	" + fields);
            }
            return;
        }
        var fixture = new GameEventRecords();
        fixture.start();
        var hex = HexFormat.of();
        var rows = args[0].equals("verify") ? Files.readAllLines(Path.of(args[1])) : List.<String>of();
        Tracker tracker = fixture.game.getTracker();
        for (int i = 0; i < types.size(); i++) {
            Class<?> type = types.get(i);
            GameEvent event = fixture.event(type);
            if (args[0].equals("capture")) {
                var wrapped = TrackableSerializer.wrapEvents(List.of(event), tracker);
                if (wrapped.size() != 1) throw new AssertionError("Couldn't wrap " + type);
                byte[] data = ((TrackableSerializer.WrappedEvent) wrapped.getFirst()).data();
                System.out.println(type.getName() + "	" + hex.formatHex(data));
            } else {
                String[] row = rows.get(i).split("	", 2);
                if (!row[0].equals(type.getName())) throw new AssertionError("Missing " + type.getName());
                var wrapped = new TrackableSerializer.WrappedEvent(hex.parseHex(row[1]));
                var decoded = TrackableSerializer.unwrapEvents(List.of(wrapped), tracker);
                if (decoded.size() != 1 || !value(event).equals(value(decoded.getFirst()))) {
                    throw new AssertionError(type.getName() + " expected " + value(event) + ", decoded "
                            + (decoded.isEmpty() ? "nothing" : value(decoded.getFirst())));
                }
            }
        }
        if (args[0].equals("verify") && rows.size() != types.size()) throw new AssertionError("Unexpected event rows");
    }
}
