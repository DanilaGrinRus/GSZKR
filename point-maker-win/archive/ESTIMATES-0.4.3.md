# GSZKR Point Maker 0.4.3 · RTX 4070 12 GB

[Русский](#русский) · [Mainnet test log](TEST-0.4.3-RU.md) · [Guide](GUIDE-0.4.3.md#english)

## Estimates for one machine

These are **planning scenarios**, for a single update to a fixed target on one continuously running GPU. No daily, weekly, monthly or six-month end-to-end run was timed. Serving an existing verified set can start immediately after verification.

| Gap | Observed blocks | M3 + M5 + M5.1 only | All four, 104,295 M6 outputs redone | All four, 354,151 M6 outputs redone |
|---|---:|---:|---:|---:|
| 1 day | 1,392 | 1.5 h | 3.4 days | 11.5 days |
| 7 days | 10,029 | 11 h | 3.8 days | 11.9 days |
| 30 days | 43,037 | 2 days | 5.4 days | 13.4 days |
| 180 days | 258,427 | 12 days | 15.3 days | 23.4 days |

The measured Windows run from 4,149,868 to 4,149,869 took **120.674 s**. That block had one output and no inputs. The previous M6 could be reused in full. In a real 24-hour window ending at 4,149,868 there were 1,699 new outputs and 1,377 spends of older outputs. The earliest changed leaf, 7,828,122, falls in the batch starting at 7,819,830. Of 354,151 live outputs, 249,856 precede that boundary. The remaining 104,295 illustrate the cost of redoing the affected suffix if that prefix was available.

Each row uses the same two illustrative M6 workloads. The earliest affected position for each longer interval was not measured. A different spend pattern, cache, output count, GPU, network or archive availability can change the result in either direction. These columns are neither a confidence interval nor a promised maximum. The target moves while the prover works.

### Calculation

The four windows end at Mainnet 4,149,868 and start at 4,148,476, 4,139,839, 4,106,831 and 3,891,441. Use about four seconds per block for history, kernels, kernel history and overhead. This is a provisional model. The [64-header RTX 4070 run](../../M3-prover/demo/mainnet-extension/log.txt) measured 94.832 seconds for 22 segments plus 2.471 seconds for the join. For M6 we model 82 segments per 128 live outputs from an optimized guest execution sample, using the same seconds per segment and 2.5 seconds per join. This extrapolates across programs. The 128-output proving time on this GPU has not been measured.

```text
seconds = 4 × blocks + ceil(reproved_outputs / 128) × (82 × 94.832 / 22 + 2.5)
```

A future incremental M6 design would need to verify bitmap changes and new outputs. An initial engineering target of 2–4 hours per daily increment depends on a low-cost transition proof. This is unmeasured and outside 0.4.3.

## Русский

Это **расчётные сценарии** для одного обновления до фиксированной высоты при непрерывной работе одной видеокарты. Длительные прогоны за эти периоды не проводились. Проверенный комплект можно раздавать во время расчёта.

| Перерыв | Блоков в выборке | Только M3 + M5 + M5.1 | Все четыре, повторно 104 295 выходов M6 | Все четыре, повторно 354 151 выход M6 |
|---|---:|---:|---:|---:|
| Сутки | 1 392 | 1,5 часа | 3,4 дня | 11,5 дня |
| Неделя | 10 029 | 11 часов | 3,8 дня | 11,9 дня |
| 30 дней | 43 037 | 2 дня | 5,4 дня | 13,4 дня |
| 180 дней | 258 427 | 12 дней | 15,3 дня | 23,4 дня |

**Замер на Windows** с 4 149 868 до 4 149 869 занял **120,674 с**. В этом блоке один выход и нет входов. Прежнюю M6 удалось использовать целиком. За реальные сутки перед 4 149 868 создали 1 699 выходов и потратили 1 377 выходов, существовавших до начала суток. Самый ранний затронутый лист 7 828 122 попал в пакет с началом 7 819 830. До этой границы находилось 249 856 из 354 151 неизрасходованного выхода. При наличии такого сохранённого префикса пересчёт затронул бы 104 295 выходов.

В каждой строке взяты одни и те же два объёма M6. Глубина самого раннего расхода за длинные периоды отдельно не измерялась. Столбцы показывают зависимость от глубины пересчёта. Фактическое время может выходить за эти пределы в обе стороны. Влияют расходы, размер снимка, сохранённые доказательства, доступность архивных пиров и производительность карты. За время расчёта цель может сдвинуться.

Окна заканчиваются на 4 149 868. В формуле выше заложено 4 секунды на блок для M3, M5, M5.1 и накладных расходов. Для M6 взято 82 сегмента на 128 выходов из прогона оптимизированной программы. Время сегмента оценено по [замеру M3 на RTX 4070](../../M3-prover/demo/mainnet-extension/log.txt). Это перенос оценки между программами. Прямого замера доказательства M6 на 128 выходах этой картой пока нет.

Ориентир для будущей инкрементальной M6 составляет 2–4 часа за суточный прирост при недорогом доказательстве перехода. Это гипотеза для испытаний. В 0.4.3 такой оптимизации нет.
