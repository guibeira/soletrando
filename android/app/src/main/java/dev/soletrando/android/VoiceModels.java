package dev.soletrando.android;

import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.stream.Collectors;

final class VoiceModels {
    static final String TINY = "whisper-tiny";
    private static final List<String> SUGGESTED = List.of("whisper-base", TINY, "whisper-small");

    private VoiceModels() {}

    record Model(String id, String name, long bytes, boolean installed, List<String> languages) {
        boolean supports(String language, List<String> whisperLanguages) {
            if ("auto".equals(language)) return languages.contains("multilingual");
            String code = primary(language);
            return languages.contains("multilingual") && whisperLanguages.contains(code)
                    || languages.stream().anyMatch(value -> primary(value).equals(code));
        }

        String description() {
            return switch (id) {
                case "whisper-base" -> "Recommended · Balance of speed and accuracy";
                case TINY -> "Fastest · Smallest download";
                case "whisper-small" -> "More accurate · Needs more resources";
                default -> installed ? "Already on your engine" : "Compatible speech model";
            };
        }
    }

    static List<Model> recommend(List<Model> catalog, List<String> whisperLanguages, String language) {
        List<Model> supported = catalog.stream().filter(model -> model.supports(language, whisperLanguages))
                .collect(Collectors.toList());
        List<Model> suggestions = supported.stream().filter(model -> SUGGESTED.contains(model.id()) || model.installed())
                .sorted(Comparator.comparingInt((Model model) -> {
                    int rank = SUGGESTED.indexOf(model.id());
                    return rank < 0 ? SUGGESTED.size() : rank;
                }).thenComparingLong(Model::bytes)).collect(Collectors.toList());
        if (!suggestions.isEmpty()) return suggestions;
        supported.sort(Comparator.comparingLong(Model::bytes));
        return supported;
    }

    private static String primary(String value) {
        int separator = value.indexOf('-');
        return (separator < 0 ? value : value.substring(0, separator)).toLowerCase(Locale.ROOT);
    }
}
