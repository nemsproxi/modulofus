/** « +38 % », « −25 % ». */
export const swing = ({ price, usual }: { price: number; usual: number }) => `${price > usual ? '+' : '−'}${Math.round(Math.abs(price - usual) * 100 / usual)} %`
