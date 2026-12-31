import { Button } from "../../components/ui/button.tsx";
import { monthDay } from "../../dates.ts";
import { about, exact, type Every } from "../../money.ts";
import { Select } from "../../parts/fields.tsx";
import { phone } from "../../phone.ts";
import { ToCalendar } from "../../parts/Shell.tsx";
import { Typed, written } from "../../parts/Typed.tsx";
import { Box, Row, useMoney } from "./parts.tsx";

const every: Record<Every, string> = { month: "a month", year: "a year", once: "once" };

export const Bills = () => {
  const { view, act } = useMoney();
  const save = (id: number | null, before: string) => (text: string) => act({ bill: { id, text } }, written(before, text));
  const cards = view.accounts.filter((a) => a.kind === "card" && a.minimum > 0);
  const next = view.bills.flatMap((b) => b.next ?? []).sort()[0];
  return (
    <div className="grid shrink-0 gap-4 pb-6">
      {view.repeats.length > 0 && (
        <Box title="Found in statements">
          {view.repeats.map((r) => (
            <div
              key={r.key}
              className="flex min-h-[53px] items-center gap-2 border-t border-line phone:flex-wrap phone:py-2.5 phone:[&>button]:flex-1"
            >
              <span className="min-w-0 flex-1 truncate font-semibold phone:basis-full">{r.text}</span>
              <Button size="small" onClick={() => void act({ not_a_bill: r.key }, "Not a bill")}>
                Not a bill
              </Button>
              <Button size="small" variant="solid" onClick={() => void act({ bill: { id: null, text: r.text } }, `${r.text} added`)}>
                Add
              </Button>
            </div>
          ))}
        </Box>
      )}
      <Box title="Bills" side={<ToCalendar day={next} />}>
        {view.bills.map((b) => (
          <div
            key={b.id}
            className="grid min-h-[54px] grid-cols-[1fr_auto] items-center gap-x-4 border-t border-line phone:gap-x-2 phone:pt-0.5 phone:pb-1.5"
          >
            <Typed
              text={b.text}
              name="Bill"
              empty="Name, amount and day"
              save={save(b.id, b.text)}
              className="h-[25px] self-end phone:col-span-2 phone:h-11"
            />
            {b.cents !== null && (
              <span className="row-span-2 flex items-center gap-2 font-semibold phone:order-last phone:row-span-1">
                {!phone && exact(b.cents)}
                <Select
                  aria-label={`${b.title}, how often`}
                  className="h-[34px] !w-[104px] !px-2"
                  value={b.every}
                  onChange={(e) => void act({ every: [b.id, e.target.value as Every] }, `${b.title} saved`)}
                >
                  {Object.entries(every).map(([k, text]) => (
                    <option key={k} value={k}>
                      {text}
                    </option>
                  ))}
                </Select>
              </span>
            )}
            <span className={`self-start text-[14px] leading-[19px] phone:self-center ${b.cents && b.next ? "text-mid" : "text-alert"}`}>
              {!b.cents ? "Needs an amount" : b.next ? `Next ${monthDay(b.next)}` : b.every === "once" ? "Over" : "Needs a day"}
            </span>
          </div>
        ))}
        <div key={`new ${view.bills.length}`} className="flex h-[45px] border-t border-line">
          <Typed text="" name="Bill" empty="Name, amount and day" save={save(null, "")} />
        </div>
        <Row name="Total" strong>
          {about(view.monthly_bills)} a month, {about(view.monthly_bills * 12)} a year
        </Row>
      </Box>
      {cards.length > 0 && (
        <Box title="Card minimums">
          {cards.map((c) => (
            <Row key={c.id} name={`${c.name}, day ${c.due}`} strong>
              {exact(c.minimum)} a month
            </Row>
          ))}
        </Box>
      )}
    </div>
  );
};
