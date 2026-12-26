import logoUrl from '@/assets/marreq-logo.png';

/**
 * The official Marreq mark. Decorative (`alt=""`): always place it next to the
 * product name, or inside a link or heading that already names Marreq.
 * `max-w-none` keeps its size in the collapsed sidebar, whose padding is wider than the logo allows.
 */
export default function BrandLogo({ className = 'h-6 w-9' }: { className?: string }) {
  return (
    <img
      src={logoUrl}
      alt=""
      width={254}
      height={169}
      className={`${className} max-w-none shrink-0 object-contain`}
      data-testid="brand-logo"
    />
  );
}
