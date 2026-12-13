package forge.gui.control;

import com.google.common.eventbus.Subscribe;
import forge.game.Game;
import forge.game.card.CardView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventBlockersDeclared;
import forge.game.event.GameEventCardChangeZone;
import forge.game.event.GameEventCardDamaged;
import forge.game.zone.ZoneType;
import forge.gui.interfaces.IGuiGame;
import forge.util.MyRandom;
import java.io.IOException;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.StringJoiner;
import java.util.TreeMap;
import java.util.stream.Collectors;
import org.testng.ITestListener;
import org.testng.ITestResult;

/** Records the inputs, state transitions and emitted batches of the original tests. */
public final class ForwarderTrace implements ITestListener {
    private static final ThreadLocal<ForwarderTrace> CURRENT = new ThreadLocal<>();

    private final StringBuilder trace = new StringBuilder();
    private final Map<GameEvent, ArrayDeque<Integer>> eventIds = new IdentityHashMap<>();
    private Map<Integer, ZoneType> previousZones = Map.of();
    private int nextEvent;
    private boolean receiving;

    @Override
    public void onTestStart(ITestResult result) {
        MyRandom.setRandom(new Random(42));
        CURRENT.set(new ForwarderTrace());
    }

    @Override
    public void onTestSuccess(ITestResult result) {
        var current = CURRENT.get();
        CURRENT.remove();
        var output = Path.of(System.getProperty("forge.forwarder.trace"));
        try {
            Files.writeString(output.resolve(result.getMethod().getMethodName() + ".tsv"), current.trace);
        } catch (IOException e) {
            throw new IllegalStateException("cannot write event trace", e);
        }
    }

    @Override
    public void onTestFailure(ITestResult result) {
        CURRENT.remove();
    }

    public static GameEventForwarder capture(Game game, IGuiGame downstream) {
        return CURRENT.get().attach(game, downstream);
    }

    @SuppressWarnings("unchecked")
    private GameEventForwarder attach(Game game, IGuiGame downstream) {
        trace.append("Z\t").append(zoneChanges(game)).append('\n');
        var receiver = (IGuiGame) Proxy.newProxyInstance(
                IGuiGame.class.getClassLoader(), new Class<?>[] { IGuiGame.class }, (proxy, method, args) -> {
                    if ("handleGameEvents".equals(method.getName())) {
                        batch(game, (List<GameEvent>) args[0]);
                    }
                    return method.invoke(downstream, args);
                });
        return new GameEventForwarder(receiver) {
            @Override
            @Subscribe
            public void receiveGameEvent(GameEvent event) {
                record(game, event);
                receiving = true;
                try {
                    super.receiveGameEvent(event);
                } finally {
                    receiving = false;
                }
            }

            @Override
            public void flush() {
                if (!receiving) trace.append("F\t").append(zoneChanges(game)).append('\n');
                super.flush();
            }
        };
    }

    private void record(Game game, GameEvent event) {
        eventIds.computeIfAbsent(event, unused -> new ArrayDeque<>()).add(nextEvent++);
        var details = "-";
        if (event instanceof GameEventCardChangeZone move) {
            details = move.card().getId() + ":" + zone(move.from() == null ? null : move.from().zoneType())
                    + ":" + zone(move.to() == null ? null : move.to().zoneType());
        } else if (event instanceof GameEventCardDamaged damage) {
            details = Integer.toString(damage.card().getId());
        } else if (event instanceof GameEventBlockersDeclared blocks) {
            details = blocks.blockers().values().stream().flatMap(group -> group.values().stream())
                    .map(CardView::getId).distinct().sorted().map(String::valueOf)
                    .collect(Collectors.joining(","));
            if (details.isEmpty()) details = "-";
        }
        trace.append("E\t").append(event.getClass().getName()).append('\t').append(details)
                .append('\t').append(zoneChanges(game)).append('\n');
    }

    private void batch(Game game, List<GameEvent> events) {
        var ids = new StringJoiner(",");
        for (var event : events) {
            var occurrences = eventIds.get(event);
            ids.add(Integer.toString(occurrences.removeFirst()));
            if (occurrences.isEmpty()) eventIds.remove(event);
        }
        int state = 1;
        for (var entry : zonesOf(game).entrySet()) {
            state = 31 * (31 * state + entry.getKey()) + entry.getValue().name().hashCode();
        }
        trace.append("B\t").append(ids).append('\t').append(state).append('\n');
    }

    private String zoneChanges(Game game) {
        var changes = new TreeMap<Integer, ZoneType>();
        var now = zonesOf(game);
        for (var entry : now.entrySet()) {
            if (entry.getValue() != previousZones.get(entry.getKey())) {
                changes.put(entry.getKey(), entry.getValue());
            }
        }
        for (var id : previousZones.keySet()) {
            if (!now.containsKey(id)) changes.put(id, null);
        }
        previousZones = now;
        var values = new StringJoiner(",");
        changes.forEach((id, zone) -> values.add(id + ":" + zone(zone)));
        return changes.isEmpty() ? "-" : values.toString();
    }

    private static Map<Integer, ZoneType> zonesOf(Game game) {
        var zones = new TreeMap<Integer, ZoneType>();
        for (var card : game.getCardsInGame()) {
            if (card.getZone() != null) zones.put(card.getId(), card.getZone().getZoneType());
        }
        return zones;
    }

    private static String zone(ZoneType zone) {
        return zone == null ? "-" : zone.name();
    }
}
