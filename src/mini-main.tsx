import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import MiniPlayer from './pages/MiniPlayer';
import { MotionConfig } from 'framer-motion';
import './styles.css';

// The native mini window is transparent: html/body/#root must not paint an
// opaque background, otherwise the CSS-rounded card shows rectangle corners.
document.documentElement.classList.add('mini-window');
document.body.classList.add('mini-window');

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <MotionConfig reducedMotion="user">
      <MiniPlayer />
    </MotionConfig>
  </StrictMode>,
);
